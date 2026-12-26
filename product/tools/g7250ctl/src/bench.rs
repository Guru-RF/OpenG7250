// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! `g7250ctl bench`: one command of Table A1-2, or the update flow, for tb's run against the
//! reference model (T-A1-93; 0070). Non-interactive; the last line on stdout is one JSON object:
//!
//! - `command`: the Table A1-2 name, or `update`;
//! - `status`: the reply's status (Table A1-3), `null` when no reply came; for `update`, the
//!   status of `UPDATE_ACTIVATE`'s reply, or of the reply that ended the flow;
//! - `ids`: every request id the run used, in order (`GET_CHALLENGE`, `IDENTIFY`, `READ_LOG` and
//!   `END_WRITE_SESSION` included); `requests` the same requests with their command, number of
//!   sends and status;
//! - `retransmits`: the retransmissions of all those requests together;
//! - `reset_done` (`RESTART`, `FACTORY_RESET`, `UPDATE_ACTIVATE`, `ROLLBACK`, `update`):
//!   `{"how": "identify"}` when the reply came and `IDENTIFY` then showed the restart, `{"how":
//!   "log"}` when the reply was lost and `IDENTIFY` and the log showed that the request ran (A1.4
//!   "Requests that end in a reset"; 0074), `null` when neither showed it;
//! - `refused` (`update`): `{"reason": WORD, "detail": TEXT}` for a package file refused before
//!   `UPDATE_BEGIN`: `length`, `magic`, `header_version`, `signature_length` or `hash` (Annex M
//!   "Package file"; nothing sent), `unreadable`, or `slot` (no package for the slot not
//!   running, after `IDENTIFY`);
//! - `error`: what went wrong, when the run did not end with status 0.
//!
//! Each authenticated request takes its own challenge, and a write that may have opened a write
//! session is followed by `END_WRITE_SESSION` (A1.10), so that the next run, from another port,
//! does not meet 35. A reply is never retried with a new challenge (A1.4).

use std::net::SocketAddr;
use std::time::Duration;

use g7250_proto::mgmt::{auth, Command};
use g7250_proto::mgmt_host::{self, PackageFileError};

use crate::reads::Failure;
use crate::render::Json;
use crate::secret::Secret;
use crate::transport::{Client, Sent};
use crate::update::{self, Event, Options, PackageFile, Waits};
use crate::{exit, rfpathtest, writes};

/// Table A1-2: every command by name and code.
pub const COMMANDS: [(&str, u16); 28] = [
    ("IDENTIFY", 0x0001),
    ("GET_STATS", 0x0002),
    ("GET_CHALLENGE", 0x0010),
    ("SET_FIRST_SECRET", 0x0011),
    ("CHANGE_SECRET", 0x0012),
    ("END_WRITE_SESSION", 0x0013),
    ("GET_CONFIG", 0x0020),
    ("SET_CONFIG", 0x0021),
    ("FACTORY_RESET", 0x0022),
    ("SWITCH_LEVEL", 0x0023),
    ("RESTART", 0x0024),
    ("READ_LOG", 0x0030),
    ("CLEAR_LOG", 0x0031),
    ("UPDATE_BEGIN", 0x0040),
    ("UPDATE_BLOCK", 0x0041),
    ("UPDATE_VERIFY", 0x0042),
    ("UPDATE_ACTIVATE", 0x0043),
    ("UPDATE_ABORT", 0x0044),
    ("UPDATE_STATUS", 0x0045),
    ("ROLLBACK", 0x0046),
    ("RETURN_TO_STOCK", 0x0050),
    ("ENTER_VENDOR_RECOVERY", 0x0051),
    ("GET_CALIBRATION", 0x0060),
    ("SET_CALIBRATION", 0x0061),
    ("CLEAR_CALIBRATION", 0x0062),
    ("GET_SENSORS_RAW", 0x0063),
    ("SET_MEASUREMENT_FLAG", 0x0070),
    ("RF_PATH_TEST", rfpathtest::CODE),
];

/// The code of a Table A1-2 name (any case).
pub fn code_of(name: &str) -> Option<u16> {
    COMMANDS.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, c)| *c)
}

pub fn name_of(code: u16) -> String {
    COMMANDS.iter().find(|(_, c)| *c == code).map_or_else(|| format!("0x{code:04x}"), |(n, _)| n.to_string())
}

/// Whether the command carries the HMAC trailer (Table A1-2 column "Auth").
pub fn needs_auth(code: u16) -> bool {
    Command::from_u16(code).is_none_or(Command::needs_auth)
}

/// The requests that end in a commanded reset (A1.4; A1.9).
fn resets(code: u16) -> Option<Command> {
    Command::from_u16(code).filter(|c| matches!(c, Command::Restart | Command::FactoryReset | Command::UpdateActivate | Command::Rollback))
}

/// The payload a command takes when none is given: the empty one where Annex M has no payload,
/// `READ_LOG` from the oldest entry, `UPDATE_ACTIVATE` "permanent 0", `SET_FIRST_SECRET` the
/// secret. `None`: the command needs `--payload`.
pub fn default_payload(code: u16, secret: Option<&Secret>) -> Option<Vec<u8>> {
    match Command::from_u16(code) {
        Some(Command::ReadLog) => Some(vec![0; 4]),
        Some(Command::UpdateActivate) => Some(mgmt_host::activate_request(false).to_vec()),
        Some(Command::SetFirstSecret) => secret.map(|s| s.bytes().to_vec()),
        Some(
            Command::Identify
            | Command::GetStats
            | Command::GetChallenge
            | Command::EndWriteSession
            | Command::GetConfig
            | Command::FactoryReset
            | Command::Restart
            | Command::ClearLog
            | Command::UpdateVerify
            | Command::UpdateAbort
            | Command::UpdateStatus
            | Command::Rollback
            | Command::ReturnToStock
            | Command::EnterVendorRecovery
            | Command::GetCalibration
            | Command::ClearCalibration
            | Command::GetSensorsRaw,
        ) => Some(Vec::new()),
        _ => None,
    }
}

/// How the reset of a request that ends in one was shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// The reply came, and `IDENTIFY` then showed the restart.
    Identify,
    /// The reply was lost; `IDENTIFY` fits the request and the log names it (or, for a
    /// `FACTORY_RESET` with the log lost, tag 11 went from set to clear; reported as `identify`).
    Log,
}

/// The result of one run.
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub command: String,
    pub status: Option<u16>,
    pub requests: Vec<Sent>,
    /// `Some` for the requests that end in a reset and `update`: whether, and how, it was shown.
    pub reset_done: Option<Option<How>>,
    /// `refused`: one word (`package_word`, `SLOT`, `UNREADABLE`) and the text.
    pub refused: Option<(String, String)>,
    pub error: Option<String>,
    /// The exit code (README "Exit codes").
    pub exit: u8,
}

impl Report {
    fn new(command: &str) -> Report {
        Report { command: command.to_string(), ..Default::default() }
    }

    fn failed(&mut self, f: &Failure) {
        if let Failure::Status(a, _) = f {
            self.status = Some(a.status_code);
        }
        self.error = Some(f.to_string());
        self.exit = f.exit_code();
    }

    /// The JSON line.
    pub fn json(&self) -> String {
        let opt = |v: Option<u16>| v.map_or("null".into(), |s| s.to_string());
        let mut j = Json::obj()
            .s("command", &self.command)
            .raw("status", opt(self.status))
            .raw("ids", Json::array(self.requests.iter().map(|r| r.id.to_string())))
            .raw("retransmits", self.requests.iter().map(|r| r.sends.saturating_sub(1) as u64).sum::<u64>())
            .raw(
                "requests",
                Json::array(self.requests.iter().map(|r| Json::obj().s("command", &name_of(r.code)).raw("id", r.id).raw("sends", r.sends).raw("status", opt(r.status)).end())),
            );
        if let Some(done) = self.reset_done {
            let how = match done {
                Some(How::Identify) => Json::obj().s("how", "identify").end(),
                Some(How::Log) => Json::obj().s("how", "log").end(),
                None => "null".into(),
            };
            j = j.raw("reset_done", how);
        }
        if let Some((word, detail)) = &self.refused {
            j = j.raw("refused", Json::obj().s("reason", word).s("detail", detail).end());
        }
        if let Some(e) = &self.error {
            j = j.s("error", e);
        }
        j.end()
    }
}

/// How long the run waits for the radio to answer again after a reset whose reply came.
pub const RESTART_WAIT: Duration = Duration::from_secs(30);

/// One command of Table A1-2. `secret` is needed for an authenticated command and for
/// `SET_FIRST_SECRET` (the secret it sets); `new_secret` for `CHANGE_SECRET`.
pub fn command(client: &mut Client, to: SocketAddr, code: u16, payload: &[u8], secret: Option<&Secret>, new_secret: Option<&Secret>) -> Report {
    client.record = Some(Vec::new());
    let mut rep = Report::new(&name_of(code));
    run_command(client, to, code, payload, secret, new_secret, &mut rep);
    rep.requests = client.record.take().unwrap_or_default();
    rep
}

fn run_command(client: &mut Client, to: SocketAddr, code: u16, payload: &[u8], secret: Option<&Secret>, new_secret: Option<&Secret>, rep: &mut Report) {
    let ordinary = 1 + client.policy.retransmits;
    let sends = Command::from_u16(code).map_or(ordinary, |c| client.policy.sends(c));
    if !needs_auth(code) {
        match client.request_code(to, code, payload, None, sends) {
            Ok(a) => {
                rep.status = Some(a.status_code);
                rep.exit = if a.ok() { exit::OK } else { exit::STATUS };
            }
            Err(e) => rep.failed(&Failure::Transport(e)),
        }
        return;
    }
    let Some(secret) = secret else {
        rep.error = Some(format!("{} needs the secret (--secret-file or G7250_SECRET)", rep.command));
        rep.exit = exit::USAGE;
        return;
    };
    if let Some(cmd) = resets(code) {
        rep.reset_done = Some(None);
        match writes::resetting(client, to, secret, cmd, payload) {
            Ok(writes::Resetting::ResetSeen { evidence }) => {
                rep.reset_done = Some(Some(match evidence {
                    writes::ResetEvidence::Log(_) => How::Log,
                    writes::ResetEvidence::SecretCleared => How::Identify,
                }));
                rep.exit = exit::OK;
            }
            Ok(writes::Resetting::Answered(a, before)) => {
                rep.status = Some(a.status_code);
                if a.ok() {
                    match writes::wait_for_restart(client, to, before, RESTART_WAIT) {
                        Ok(_) => {
                            rep.reset_done = Some(Some(How::Identify));
                            rep.exit = exit::OK;
                        }
                        Err(f) => rep.failed(&f),
                    }
                } else {
                    // As `restart` and `rollback`: a refused RESTART holds no session to end.
                    if cmd != Command::Restart && writes::may_hold_session(a.status_code) {
                        let _ = writes::end_session(client, to, secret);
                    }
                    rep.failed(&Failure::Status(a, cmd));
                }
            }
            Err(f) => rep.failed(&f),
        }
        return;
    }
    let ch = match writes::challenge(client, to) {
        Ok(ch) => ch,
        Err(f) => return rep.failed(&f),
    };
    // CHANGE_SECRET: the new secret masked with the old one and this challenge (A1.10).
    let change = Command::from_u16(code) == Some(Command::ChangeSecret);
    if change && new_secret.is_none() {
        rep.error = Some("CHANGE_SECRET needs --new-secret-file".into());
        rep.exit = exit::USAGE;
        return;
    }
    let masked = new_secret.filter(|_| change).map(|new| auth::change_secret_mask(secret.bytes(), &ch, new.bytes()));
    let payload = masked.as_ref().map_or(payload, |m| &m[..]);
    let end_with = new_secret.filter(|_| change).unwrap_or(secret);
    match client.request_code(to, code, payload, Some((secret.bytes(), &ch)), sends) {
        Ok(a) => {
            rep.status = Some(a.status_code);
            rep.exit = if a.ok() { exit::OK } else { exit::STATUS };
            if code != Command::EndWriteSession as u16 && writes::may_hold_session(a.status_code) {
                // After a CHANGE_SECRET that took, the session is the new secret's.
                let key = if a.ok() { end_with } else { secret };
                if let Err(f) = writes::end_session(client, to, key) {
                    eprintln!("g7250ctl: END_WRITE_SESSION after {}: {f}", rep.command);
                }
            }
        }
        Err(e) => rep.failed(&Failure::Transport(e)),
    }
}

/// The word `refused.reason` gives for each package file check (Annex M "Package file"; tb).
pub fn package_word(e: PackageFileError) -> &'static str {
    match e {
        PackageFileError::Length { .. } => "length",
        PackageFileError::Magic => "magic",
        PackageFileError::HeaderVersion(_) => "header_version",
        PackageFileError::SignatureLength(_) => "signature_length",
        PackageFileError::Hash => "hash",
    }
}

/// `refused.reason` for a file that cannot be read.
pub const UNREADABLE: &str = "unreadable";
/// `refused.reason` when no package given is for the slot not running (after `IDENTIFY`).
pub const SLOT: &str = "slot";

/// A package file refused before anything is sent: `reason` one word, `detail` the text.
pub fn refused(reason: &str, detail: String) -> Report {
    Report { command: "update".into(), refused: Some((reason.to_string(), detail)), exit: exit::ERROR, ..Default::default() }
}

/// Every package file read and checked, before anything is sent; the first that fails is
/// refused with its word.
pub fn load_packages(paths: &[std::path::PathBuf]) -> Result<Vec<PackageFile>, Box<Report>> {
    let mut out = Vec::new();
    for p in paths {
        let name = p.display().to_string();
        let bytes = std::fs::read(p).map_err(|e| Box::new(refused(UNREADABLE, format!("{name}: {e}"))))?;
        if let Err(e) = mgmt_host::parse_package_file(&bytes) {
            return Err(Box::new(refused(package_word(e), format!("{name}: refused, nothing sent: {}", update::package_error(e)))));
        }
        out.push(PackageFile::from_bytes(&name, bytes).map_err(|d| Box::new(refused("package", d)))?);
    }
    Ok(out)
}

/// The update flow (A1.8): the package for the slot not running, every block, the verify (with
/// one round of every block again after a 55), the activation, and the restart and
/// self-confirmation read back with `IDENTIFY`.
pub fn update(client: &mut Client, to: SocketAddr, secret: &Secret, packages: &[PackageFile], downgrade: bool) -> Report {
    client.record = Some(Vec::new());
    let mut rep = Report::new("update");
    let mut how = None;
    let mut slot_error = None;
    let opts = Options { downgrade, resume: false, verify_retries: 1, wait: Some(Waits::default()) };
    let r = update::install(client, to, secret, packages, opts, &mut |e| match e {
        Event::ReplyLostResetSeen { .. } => how = Some(How::Log),
        Event::Restarted { cause: Some(_) } => how = Some(How::Identify),
        _ => {}
    });
    rep.requests = client.record.take().unwrap_or_default();
    let activate = rep.requests.iter().rev().find(|s| s.code == Command::UpdateActivate as u16).copied();
    if activate.is_some() {
        rep.reset_done = Some(how);
    }
    // With its reply lost, UPDATE_ACTIVATE has no status of its own (the 33 to a retransmission
    // is in `requests`), as for RESTART.
    let activate_status = if how == Some(How::Log) { None } else { activate.and_then(|s| s.status) };
    match r {
        Ok(_) => {
            rep.status = activate_status;
            rep.exit = exit::OK;
        }
        Err(f) => {
            // No package for the other slot: refused before UPDATE_BEGIN too, after IDENTIFY.
            if !rep.requests.iter().any(|s| s.code == Command::UpdateBegin as u16) && matches!(f, Failure::Decode { .. }) {
                slot_error = Some(f.to_string());
            }
            rep.failed(&f);
            if rep.status.is_none() {
                rep.status = activate_status;
            }
        }
    }
    if let Some(s) = slot_error {
        rep.refused = Some((SLOT.to_string(), s));
    }
    rep
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_of_the_crate_has_its_table_name() {
        for c in Command::ALL {
            let name = name_of(c as u16);
            assert!(!name.starts_with("0x"), "{c:?}");
            assert_eq!(code_of(&name), Some(c as u16));
            assert_eq!(name.replace('_', "").to_lowercase(), format!("{c:?}").to_lowercase(), "{c:?}");
        }
        assert_eq!(code_of("rf_path_test"), Some(0x0071));
        assert!(needs_auth(0x0071));
        assert!(!needs_auth(0x0001));
    }

    #[test]
    fn payload_defaults_only_where_annex_m_has_one() {
        for c in ["SET_CONFIG", "SWITCH_LEVEL", "UPDATE_BEGIN", "UPDATE_BLOCK", "SET_CALIBRATION", "SET_MEASUREMENT_FLAG", "RF_PATH_TEST", "CHANGE_SECRET"] {
            assert_eq!(default_payload(code_of(c).unwrap(), None), None, "{c}");
        }
        assert_eq!(default_payload(0x0030, None), Some(vec![0; 4]));
        assert_eq!(default_payload(0x0011, None), None, "SET_FIRST_SECRET takes the secret");
        assert_eq!(default_payload(0x0024, None), Some(vec![]));
    }

    #[test]
    fn the_json_line() {
        let mut r = Report::new("RESTART");
        r.status = Some(0);
        r.requests = vec![Sent { code: 0x0001, id: 7, sends: 1, status: Some(0) }, Sent { code: 0x0024, id: 9, sends: 3, status: None }];
        r.reset_done = Some(Some(How::Log));
        let v = crate::json::parse(&r.json()).unwrap();
        assert_eq!(v.get("command").and_then(|v| v.str()), Some("RESTART"));
        assert_eq!(v.get("retransmits").and_then(|v| v.int()), Some(2));
        assert_eq!(v.get("reset_done").and_then(|v| v.get("how")).and_then(|v| v.str()), Some("log"));
        assert_eq!(v.get("ids").map(|v| v.write()), Some("[7,9]".into()));
        assert!(v.get("refused").is_none());
        let p = refused("magic", "x: refused, nothing sent: not a package file".into());
        let v = crate::json::parse(&p.json()).unwrap();
        assert_eq!(v.get("status").map(|v| v.kind()), Some("null"));
        assert_eq!(v.get("refused").and_then(|v| v.get("reason")).and_then(|v| v.str()), Some("magic"));
        assert!(v.get("refused").and_then(|v| v.get("detail")).is_some());
    }

    #[test]
    fn one_word_per_package_check() {
        let words = [
            package_word(PackageFileError::Length { file: 1, expected: None }),
            package_word(PackageFileError::Magic),
            package_word(PackageFileError::HeaderVersion(2)),
            package_word(PackageFileError::SignatureLength(1)),
            package_word(PackageFileError::Hash),
        ];
        assert_eq!(words, ["length", "magic", "header_version", "signature_length", "hash"]);
    }
}
