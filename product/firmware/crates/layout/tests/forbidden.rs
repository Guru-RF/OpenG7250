// SPDX-License-Identifier: MIT
//! Source scan: the firmware never touches the option bytes, the Backup SRAM or the RTC backup
//! registers ([HIS] HIS 15 rules 2 and 4), never sends the forbidden FPGA commands
//! ([HIS] HIS 80), and links every image at or above 0x08020000 ([HIS] HIS 10).
//!
//! The scan covers every `.rs` and `.x` file of the board workspace and the host crates, except
//! vendored third-party code; the one vendored crate is checked for its patch instead. It is a
//! backstop next to the guard types, not a replacement for them.
use std::path::{Path, PathBuf};

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        if p.is_dir() {
            if name != "target" && name != "tests" && name != "vendor" {
                files(&p, out);
            }
        } else if name.ends_with(".rs") || name.ends_with(".x") {
            out.push(p);
        }
    }
}

fn firmware_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

/// Identifiers of option-byte, backup-domain and flash-protection registers (STM32H7 PAC and
/// reference-manual names, lower case).
const FORBIDDEN: &[&str] = &[
    "optcr", "optsr_prg", "optsr_cur", "optkeyr", "optccr", "boot_prg", "prar_prg", "scar_prg",
    "wpsn_prg", "wpsgn", "bkpsram", "bkpr", "bkpram", "bdcr", "bkpsramen", "bren", "set_dbp",
    "program_option", "option_bytes",
];

#[test]
fn no_option_byte_or_backup_domain_access() {
    let mut v = Vec::new();
    files(&firmware_root().join("board"), &mut v);
    files(&firmware_root().join("crates"), &mut v);
    let me = file!();
    for f in v {
        if f.ends_with(me) {
            continue;
        }
        let text = std::fs::read_to_string(&f).unwrap().to_lowercase();
        for line in text.lines() {
            let code = line.split("//").next().unwrap();
            for id in FORBIDDEN {
                let hit = code.match_indices(id).any(|(i, _)| {
                    let before = code[..i].chars().last();
                    let after = code[i + id.len()..].chars().next();
                    let ident = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
                    !ident(before) && !ident(after)
                });
                assert!(!hit, "{} uses forbidden identifier `{id}`: {line}", f.display());
            }
        }
    }
}

#[test]
fn every_linker_script_places_flash_at_or_above_0x08020000() {
    // The FLASH region of every linker script is generated from the layout crate (build.rs,
    // `@FLASH@`; 0062): no script holds its own FLASH address, and the ranges the build scripts
    // pass lie in the application area, never in the vendor bootloader's sectors 0-1.
    let mut v = Vec::new();
    files(&firmware_root().join("board"), &mut v);
    let mut seen = 0;
    for f in v.iter().filter(|f| f.extension().is_some_and(|e| e == "x")) {
        let text = std::fs::read_to_string(f).unwrap();
        if !text.contains("MEMORY") {
            continue;
        }
        assert_eq!(text.matches("@FLASH@").count(), 1, "{}: one generated FLASH line", f.display());
        assert!(!text.lines().any(|l| l.trim().starts_with("FLASH") && l.contains("ORIGIN")), "{}: a FLASH address of its own", f.display());
        seen += 1;
    }
    assert!(seen >= 3, "expected linker scripts for the boot stage and the two slots");
    for (build, ranges) in [("board/app/build.rs", &["SLOT_A", "SLOT_B"][..]), ("board/boot/build.rs", &["BOOT_STAGE"][..])] {
        let text = std::fs::read_to_string(firmware_root().join(build)).unwrap();
        for r in ranges {
            assert!(text.contains(&format!("g7250_layout::{r}")), "{build}: {r}");
        }
    }
    for r in [g7250_layout::SLOT_A, g7250_layout::SLOT_B, g7250_layout::BOOT_STAGE] {
        assert!(r.start >= 0x0802_0000 && g7250_layout::APPLICATION_AREA.contains_span(r.start, r.len()), "{r:?}");
    }
}

#[test]
fn vendored_embassy_keeps_backup_domain_patch() {
    let root = firmware_root().join("board");
    let bd = std::fs::read_to_string(root.join("vendor/embassy-stm32-0.6.0/src/rcc/bd.rs")).unwrap();
    let at = bd.find("G7250 PATCH (no-backup-domain)").expect("patch marker missing in vendored bd.rs");
    let after = &bd[at..];
    let ret = after.find("return None;").expect("early return missing");
    let unlock = after.find("unlock();").expect("unlock call not found");
    assert!(ret < unlock, "the early return must come before the backup-domain unlock");
    // The patch in the one workspace's manifest (option (b): the board's joined it).
    let cargo = std::fs::read_to_string(firmware_root().join("Cargo.toml")).unwrap();
    assert!(cargo.contains("embassy-stm32 = { path = \"board/vendor/embassy-stm32-0.6.0\" }"), "patch.crates-io entry missing");
    let code: String = cargo.lines().map(|l| l.split('#').next().unwrap()).collect::<Vec<_>>().join("\n");
    assert!(!code.contains("gpio-init-analog"), "gpio-init-analog must stay off");
}

#[test]
fn vendored_embassy_keeps_supply_patch() {
    let h = std::fs::read_to_string(firmware_root().join("board/vendor/embassy-stm32-0.6.0/src/rcc/h.rs")).unwrap();
    assert!(h.contains("G7250 PATCH (supply-once)"), "supply-once patch marker missing");
    // The PWR_CR3 write block (it starts with `use pac::pwr::vals::Sdlevel;`) must not be
    // compiled for the RM0468 parts.
    let at = h.find("use pac::pwr::vals::Sdlevel;").expect("supply write block not found");
    let before = &h[at.saturating_sub(120)..at];
    assert!(
        before.contains("#[cfg(any(pwr_h7rm0399, pwr_h7rm0455, pwr_h7rs))]"),
        "PWR_CR3 write block enabled for RM0468: {before}"
    );
    // No unbounded voltage-ready wait is left.
    assert!(!h.contains("while !PWR.csr1().read().actvosrdy() {}"), "unbounded ACTVOSRDY wait");
    assert!(!h.contains("while !PWR.d3cr().read().vosrdy() {}"), "unbounded VOSRDY wait");
}

#[test]
fn only_the_fpga_module_touches_gpioe() {
    // [HIS] HIS 80: the FPGA bus is driven only through board/app/src/fpga.rs, behind the
    // fpga_gate permit; no other board code may name GPIOE.
    let mut v = Vec::new();
    files(&firmware_root().join("board"), &mut v);
    for f in v.iter().filter(|f| f.extension().is_some_and(|e| e == "rs")) {
        // safe.rs maps every port, E included, but acts only on the safe-state table, and
        // g7250-safety's test fpga_bus_is_never_driven_by_the_safe_state proves that table has no
        // action on port E.
        if f.ends_with("board/app/src/fpga.rs") || f.ends_with("board/common/src/safe.rs") {
            continue;
        }
        let text = std::fs::read_to_string(f).unwrap();
        for line in text.lines() {
            let code = line.split("//").next().unwrap();
            assert!(!code.contains("GPIOE") && !code.contains("PE0") && !code.contains("Port::E"), "{} touches the FPGA bus: {line}", f.display());
        }
    }
}

/// Code lines of every board and crate `.rs` file (comments cut at `//`), with its path.
fn code_lines() -> Vec<(PathBuf, String)> {
    let mut v = Vec::new();
    files(&firmware_root().join("board"), &mut v);
    files(&firmware_root().join("crates"), &mut v);
    let mut out = Vec::new();
    for f in v.into_iter().filter(|f| f.extension().is_some_and(|e| e == "rs")) {
        let text = std::fs::read_to_string(&f).unwrap();
        for line in text.lines() {
            // Code only: the comment cut off, and string literals blanked (descriptions name pins).
            let code = line.split("//").next().unwrap();
            let mut kept = String::new();
            let mut in_str = false;
            for c in code.chars() {
                if c == '"' {
                    in_str = !in_str;
                } else if !in_str {
                    kept.push(c);
                }
            }
            out.push((f.clone(), kept));
        }
    }
    out
}

#[test]
fn only_the_key_path_calls_the_rf_hooks() {
    // docs/tx-lock-audit.md: Keyer::key needs a KeyPermit, but cw_element, atu_step, atu_result
    // and atu_recall do not; they are called only by g7250_safety::keypath, between a successful
    // key and the unkey (atu_recall at the key, after the permit). drive_level (M4 S2-3) is given
    // just before a key, after the permit, and at every keyed pass; relay_state (S2-5) when the
    // key path commands the relays; key_timing (S2-4) just before a key, after the permit; unkey_poll (F3) at every pass; key_pending (fw's F2) after a key that answered false. Any other caller would bypass
    // the key path. Every method of the Keyer trait is in the list, so a new hook cannot go
    // unscanned (fw-m2's audit of bc2f62f, A5).
    // cw_sync (spec's item (2)): the keyer's inputs at every tick and paddle edge.
    const HOOKS: &[&str] = &["key", "cw_element", "cw_sync", "atu_step", "atu_result", "atu_recall", "drive_level", "relay_state", "key_timing", "unkey_poll", "key_pending", "unkey_pending", "key_settles"];
    let keypath = std::fs::read_to_string(firmware_root().join("crates/safety/src/keypath.rs")).unwrap();
    let start = keypath.find("pub trait Keyer").expect("the Keyer trait");
    let body = &keypath[start..start + keypath[start..].find("\n}\n").expect("the end of the Keyer trait")];
    let mut methods = Vec::new();
    for (i, _) in body.match_indices("fn ") {
        let name: String = body[i + 3..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
        methods.push(name);
    }
    assert_eq!(methods, HOOKS, "every Keyer method is scanned below");
    for (f, code) in code_lines() {
        if f.ends_with("crates/safety/src/keypath.rs") {
            continue;
        }
        for h in HOOKS {
            let call = if *h == "key" { ".key(&".to_string() } else { format!(".{h}(") };
            assert!(!code.contains(&call), "{} calls an RF hook outside the key path: {code}", f.display());
        }
    }
}

#[test]
fn the_ctrl_link_usart_is_never_named_so_the_link_stays_silent_and_idle_his_70() {
    // [HIS] HIS 70 (decision 0023; ON8ST's V2.0.1 check: the way back to stock needs it): the
    // Main must not transmit on USART2 (PD5 TX, PD6 RX, AF7, the CTRL cable to the Control) and
    // must keep PD5 at the idle level or high-impedance. No code of the app, the boot stage or
    // the crates names USART2, its clock select or its pins, so nothing enables, configures or
    // writes it, and no pin of the link is taken; PD5 is set only by the safe state's rule (an
    // input with pull-up, safe_state.rs pd5_is_never_driven_low), which names it as (D, 5).
    const WORDS: &[&str] = &["USART2", "usart2", "Usart2", "usart234578", "Usart234578", "PD5", "PD6"];
    let mut seen = 0;
    for (f, code) in code_lines() {
        seen += 1;
        for w in WORDS {
            assert!(!code.contains(w), "{} names {w}: {code}", f.display());
        }
    }
    assert!(seen > 1000, "the scan read the firmware ({seen} lines)");
}

#[test]
fn pc2_pa8_pc8_and_ph13_stay_at_their_reset_state_and_fpga_command_0x0b_is_never_sent_his_7ca84726() {
    // [HIS] his/next 7ca84726 (gate review 51), HIS 85 and HIS 90 for V2.0.1: PC2, PA8, PC8 and
    // PH13 are pins in use on the board, role unknown; new firmware leaves them at their reset
    // state (not driven). No product code names them, and the safe-state table has no rule for
    // them (so it neither drives nor configures them; a rule would have to leave them untouched).
    const PINS: &[&str] = &["PC2", "PA8", "PC8", "PH13", "pc2", "pa8", "pc8", "ph13"];
    let mut seen = 0;
    for (f, code) in code_lines() {
        seen += 1;
        // Whole tokens only (PC2, not PC20 nor a longer identifier).
        for tok in code.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
            assert!(!PINS.contains(&tok), "{} names {tok}: {code}", f.display());
        }
    }
    assert!(seen > 1000, "the scan read the firmware ({seen} lines)");
    let safe = std::fs::read_to_string(firmware_root().join("crates/safety/src/safe_state.rs")).unwrap();
    let code: String = safe.lines().map(|l| l.split("//").next().unwrap()).collect::<Vec<_>>().join("\n");
    for (port, pin) in [("C", 2), ("A", 8), ("C", 8), ("H", 13)] {
        let rule = format!("r({port}, {pin},");
        if let Some(i) = code.find(&rule) {
            let line = code[i..].lines().next().unwrap();
            assert!(line.contains("LeaveUntouched"), "the safe state may list P{port}{pin} only as left untouched: {line}");
        }
    }
    // HIS 80: 0x0B MUST NOT be sent: it is in the forbidden list fpga.rs checks before every
    // command, no Command has it, and fpga.rs latches a command byte only from a Command.
    let gate = std::fs::read_to_string(firmware_root().join("crates/safety/src/fpga_gate.rs")).unwrap();
    assert!(gate.contains("pub const FORBIDDEN_COMMANDS: [u8; 5] = [0x05, 0x06, 0x09, 0x0A, 0x0B];"), "0x0B forbidden");
    let fpga = board_code("app/src/fpga.rs");
    let cmd = fn_body(&fpga, "pubfncommand(");
    assert!(cmd.find("ifg7250_safety::fpga_gate::forbidden_command(c.code()){").unwrap() < cmd.find("self.drive(c.code());").unwrap(), "the check before the latch");
    assert_eq!(fpga.matches("self.drive(").count(), 2, "the command latch and the data write");
    assert!(fn_body(&fpga, "pubfnwrite(").contains("self.drive(b);"), "the other drive is the data phase");
}

#[test]
fn only_the_session_start_the_first_general_and_the_catch_up_touch_the_unasked_record_t_b4_07() {
    // T-B4-07 (B4.4 item 2): the unasked record goes once per session, also when the host's
    // CAP_REQUEST was answered less than 1 s before the start: the CAP_REQUEST answer (regport's
    // route and send_regs) never touches the unasked record's limiter, whose spacing counts only
    // its own records. In p2.rs the unasked record is reached only by these calls (the session
    // start, the first General's mark, the per-tick parts, the catch-up and the pending check).
    let p2 = board_code("app/src/p2.rs");
    let mut calls: Vec<String> = p2
        .match_indices("self.unasked.")
        .map(|(i, _)| p2[i + "self.unasked.".len()..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect())
        .collect();
    calls.sort();
    calls.dedup();
    assert_eq!(calls, ["catch_up", "mark_due", "pending", "session_started", "tick"], "the unasked record's callers");
    // fw-m2's U1: the call sites, not only the names. session_started once, in the Started arm;
    // mark_due twice: behind the start's General check and in the first-General block; none in
    // the register (7250) path, where a CAP_REQUEST is answered.
    assert_eq!(p2.matches("self.unasked.session_started();").count(), 1);
    assert_eq!(p2.matches("self.unasked.mark_due();").count(), 2);
    // From the arm's own brace (the pattern's braces come first).
    let arm = "Event::Started{owner,restart,takeover,same_host}=>{";
    let started = block_at(&p2, p2.find(arm).expect("the Started arm") + arm.len() - 1);
    assert!(started.contains("self.unasked.session_started();"), "session_started in the Started arm");
    assert!(started.contains("ifself.session.general.is_some(){self.unasked.mark_due();}"), "mark_due behind the start's General check");
    let first_general = block_at(&p2, p2.find("iffirst_general&&letSome(g)=self.session.general{").expect("the first-General block"));
    assert!(first_general.contains("self.unasked.mark_due();"), "mark_due in the first-General block");
    assert!(!fn_body(&p2, "pubfnregister_packet(").contains("unasked"), "none in the 7250 register path");
    for (f, code) in code_lines() {
        let path = f.to_string_lossy();
        if code.contains("unasked") && path.contains("board/") {
            assert!(path.ends_with("board/app/src/p2.rs"), "{} names the unasked record: {code}", f.display());
        }
    }
}

#[test]
fn a_short_duc_iq_packet_is_discarded_before_the_old_owner_notice_and_the_gap_counter_b11_3_t_b11_01() {
    // B11.3 (T-B11-01): a port-1029 packet shorter than Table B11-1 is discarded whole with no
    // effect. In p2.rs duc_iq the length check comes after the subnet check (B11.15) and before the
    // old-owner notice, the gap counter and the FIFO, and it counts the discard and returns.
    let p2 = board_code("app/src/p2.rs");
    // duc_iq is duc_iq_cpu and then the notice it asks for (item 3): the order is duc_iq_cpu's.
    let body = fn_body(&p2, "pubfnduc_iq_cpu(");
    let subnet = body.find("if!self.subnet.admit(g7250_radio::session::SUBNET_1029,from){").expect("the subnet check");
    let short = body.find("ifp.len()<g7250_radio::duc_fifo::PACKET_LEN{self.duc_iq_ignored+=1;returnfalse;}").expect("the length check, counted, returning");
    // The FIFO call as fw/v2-m3 has it (the packet's power for A3.4c goes with it), timed under
    // the lock since openg7250 on emu's tr15 (duc_lock_us_ps); one push.
    for later in ["letold_owner=self.session.owner()!=Some(from);", "self.gaps_1029.on(", "letr=f.push_with(p,now,power);"] {
        let at = body.find(later).unwrap_or_else(|| panic!("{later} in duc_iq"));
        assert!(subnet < short && short < at, "the length check before {later}");
    }
    assert_eq!(body.matches("f.push").count(), 1, "one FIFO push in duc_iq");
}

#[test]
fn port_1024_s_discovery_path_admits_no_one_by_subnet_b11_15_t_b11_12() {
    // B11.15 (T-B11-12, fw-m2's V1 on 7be5e861): the subnet filter is for the P2 data ports, not
    // for discovery; a discovery from outside the subnet is answered. discovery::on_1024 decides
    // with no subnet (proto discovery.rs test); here, the board's non-General arm of the 1024
    // receive (net.rs) makes no subnet check of its own before it acts.
    let net = board_code("app/src/net.rs");
    let recv = net.find("matchchip.udp_recv(SOCK_DISCOVERY,&mutrx){").expect("the 1024 receive");
    assert_eq!(net.matches("udp_recv(SOCK_DISCOVERY,").count(), 1, "one 1024 receive");
    let m = block_at(&net, recv);
    let arm = m.find("Ok(Some(d))=>{").expect("the non-General arm");
    let body = block_at(m, arm);
    assert!(body.contains("discovery::on_1024(&rx[..d.len],(d.src_ip,d.src_port),mac,&cfg)"), "the decision");
    for f in ["subnet.admit", "SUBNET_", "p2.subnet", "OwnSubnet", ".outside", "own_subnet"] {
        assert!(!body.contains(f), "no subnet check on the 1024 path: {f}");
    }
}

#[test]
fn p2_s_session_events_stay_as_regport_s_test_rig_restates_them_t_a2_14() {
    // fw-m2's T1 on 3337d2d9: regport's Radio::cnc restates p2.rs's session-event handling for
    // T-A2-14 (A3.6a). Here, the board keeps it: every end goes through regmap::end_session with
    // Stop as RUN_CLEARED and Takeover as EndDrop::Takeover; every start takes PA enable from the
    // session's General packet and then the kept DUC settings.
    let p2 = board_code("app/src/p2.rs");
    let body = fn_body(&p2, "fnevents_inner(");
    // From the arm's "=>{", not the pattern's own brace.
    let arm = |pat: &str| block_at(body, body.find(pat).unwrap_or_else(|| panic!("{pat}")) + pat.len() - 1);
    let ended = arm("Event::Ended{owner,reason}=>{");
    for want in [
        "EndReason::Stop=>EndDrop::Reason(DropReason::RunCleared),",
        "EndReason::Watchdog=>EndDrop::Reason(DropReason::Watchdog),",
        "EndReason::Takeover=>EndDrop::Takeover,",
        "EndReason::LinkDown=>EndDrop::Reason(DropReason::LinkDown),",
        "regmap::end_session(&mutself.regs,&mutself.tx,&mutself.key,drop,&mutrf);",
    ] {
        assert!(ended.contains(want), "the end arm: {want}");
    }
    let started = arm("Event::Started{owner,restart,takeover,same_host}=>{");
    let pa = started.find("letpa=self.session.general.is_some_and(|g|g.pa_enable);self.key.pa_enable(pa,&mutself.tx,&mutrf);").expect("PA enable from General");
    let duc = started.find("ifletSome((d,clamped))=self.session.duc_setup.take(){self.key.set_duc(d,clamped);").expect("the kept DUC settings");
    assert!(pa < duc, "PA enable, then the DUC settings");
}

#[test]
fn a_tx_mode_class_change_unkeys_before_the_tx_state_push_and_the_answer_t_b10_27() {
    // T-B10-27 (A3.9c; Table B8-2 TX_MODE_CLASS; fw-m2's T1 on c766741a): p2.rs register_packet
    // reads the class before the register map handles the packet, calls the key path's
    // mode_class_changed only when the class reads otherwise afterwards (the value in force is
    // a no-op), and does so before it queues TX_STATE (reason 10) and before it routes the
    // answer that carries the new class: the unkey precedes the new class in force (no RF runs
    // under it). On the wire the TX_STATE change goes in the event batch (B9.4, at most one per
    // 1 ms) and so follows the answer by up to 1 ms.
    let p2 = board_code("app/src/p2.rs");
    let body = fn_body(&p2, "pubfnregister_packet(");
    let read = body.find("letclass=self.regs.tx_mode_class;").expect("the class read before");
    let dispatch = body.find("d.receive(from,p,now,").expect("the register map");
    let call = body.find("ifself.regs.tx_mode_class!=class{self.key.mode_class_changed(&mutself.tx,&mutrf);}").expect("the compare and the call");
    let push = body.find("self.sync_tx_state(chip,now);").expect("TX_STATE queued");
    let answer = body.find("g7250_radio::regport::route(").expect("the answer's route");
    assert!(read < dispatch && dispatch < call && call < push && push < answer, "read, map, unkey, TX_STATE queued, answer");
    assert_eq!(body.matches("mode_class_changed(").count(), 1, "one call, under the compare");
}

#[test]
fn rf_ports_and_rf_peripherals_are_named_only_by_the_safe_state() {
    // docs/tx-lock-audit.md: the RF control pins of [HIS] HIS 85 (ports A, C, D, F, G, H and
    // B14) are written only by board/common/src/safe.rs, at their safe-state levels; the RF
    // peripherals (SPI1 shift-register chains, SPI2 PA bias/drive DAC, DAC1 RF gain) are not used
    // at all. The pins given out are the CH394's (SPI6, PG12-PG15, PB5) and the console's
    // (USART1, PB6, PB7).
    const PORTS: &[&str] = &["GPIOA", "GPIOC", "GPIOD", "GPIOF", "GPIOG", "GPIOH", "Port::A", "Port::C", "Port::D", "Port::F", "Port::G", "Port::H"];
    const PERIPHERALS: &[&str] = &["SPI1", "SPI2", "DAC1", "pac::DAC", "p.DAC"];
    // PC13: CH394 INT# ([HIS] HIS 40, VERIFIED), an input.
    const PINS_ALLOWED: &[&str] = &["PG12", "PG13", "PG14", "PG15", "PB5", "PB6", "PB7", "PC13"];
    // The first exception (0125 (a), 0127, accepted by ON8ST; its owner moved in M4 S2-5): SPI1,
    // shared by chain A, chain B and the ATU latches. SPI1 may be named only in
    // board/app/src/spi1.rs, its one owner in every build, which main.rs hands SPI1, PG11 (SCK)
    // and PD7 (MOSI) ([HIS] HIS 85 "SPI1") on its one install line, and nothing else. spi1.rs
    // drives no pin (each latch pulse is the caller's, through the safe state) and names no RF
    // port, no other RF peripheral, never PB14 and never safe::. A measurement build's
    // RF_PATH_TEST (rf_path.rs, declared and installed behind the feature `measurement`; a
    // release does not compile it) writes SPI1 only through spi1.rs.
    let main_rs = std::fs::read_to_string(firmware_root().join("board/app/src/main.rs")).unwrap();
    let gated = |item: &str| {
        let lines: Vec<&str> = main_rs.lines().map(str::trim).collect();
        let at: Vec<usize> = lines.iter().enumerate().filter(|(_, l)| l.contains(item)).map(|(i, _)| i).collect();
        !at.is_empty() && at.iter().all(|&i| i > 0 && lines[i - 1] == "#[cfg(feature = \"measurement\")]")
    };
    assert!(gated("mod rf_path;"), "main.rs declares rf_path behind the feature measurement");
    assert!(gated("rf_path::install();"), "main.rs installs rf_path behind the feature measurement");
    const SPI1_INSTALL: &str = "spi1::install(p.SPI1, p.PG11, p.PD7);";
    assert_eq!(main_rs.lines().filter(|l| l.trim() == SPI1_INSTALL).count(), 1, "main.rs installs spi1 once");
    assert!(main_rs.lines().any(|l| l.trim() == "mod spi1;"), "main.rs declares spi1");
    // The second exception (M4 S2-3; [HIS] HIS 85 "SPI2", gate review 17): the PA DAC's SPI2, in
    // every build. SPI2 may be named only in board/app/src/pa_dac.rs, which main.rs hands SPI2,
    // PB13 (SCK), PB15 (MOSI) and PB12 (LD) on its one install line, and nothing else. pa_dac.rs
    // names no RF port, no other RF peripheral, and never PB14 (the safe state's RESET;
    // rf_pins_move_only_through_the_safe_state_and_rf_path_s_fixed_functions).
    const PA_DAC_INSTALL: &str = "pa_dac::install(p.SPI2, p.PB13, p.PB15, p.PB12);";
    assert_eq!(main_rs.lines().filter(|l| l.trim() == PA_DAC_INSTALL).count(), 1, "main.rs installs pa_dac once");
    assert!(main_rs.lines().any(|l| l.trim() == "mod pa_dac;"), "main.rs declares pa_dac");
    for (f, code) in code_lines() {
        let path = f.to_string_lossy();
        if path.ends_with("board/app/src/pa_dac.rs") || (path.ends_with("board/app/src/main.rs") && code.trim() == PA_DAC_INSTALL) {
            for p in PORTS {
                assert!(!code.contains(p), "{} names an RF port: {code}", f.display());
            }
            for p in PERIPHERALS.iter().filter(|p| **p != "SPI2") {
                let hit = code.match_indices(p).any(|(i, _)| !code[i + p.len()..].starts_with(|c: char| c.is_ascii_digit()));
                assert!(!hit, "{} uses an RF peripheral other than SPI2: {code}", f.display());
            }
            for (i, _) in code.match_indices("peripherals::") {
                let rest: String = code[i + 13..].chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
                assert!(rest.is_empty() || ["SPI2", "PB12", "PB13", "PB15"].contains(&rest.as_str()), "{} takes {rest}: {code}", f.display());
            }
            for (i, _) in code.match_indices("p.P") {
                let rest: String = code[i + 2..].chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
                assert!(["PB12", "PB13", "PB15"].contains(&rest.as_str()), "{} claims pin {rest}: {code}", f.display());
            }
            for (i, _) in code.match_indices("p.SPI") {
                let rest: String = code[i + 2..].chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
                assert_eq!(rest, "SPI2", "{} claims {rest}: {code}", f.display());
            }
            for w in ["PB14", "PA_DAC_RESET", "(B, 14)", "safe::"] {
                assert!(!code.contains(w), "pa_dac.rs names {w}: {code}");
            }
            continue;
        }
        if path.ends_with("board/app/src/spi1.rs") || (path.ends_with("board/app/src/main.rs") && code.trim() == SPI1_INSTALL) {
            // Narrow: SPI1 and the pins HIS 85 gives it, nothing else. No RF port by name (the
            // pins come from safe_state), no other RF peripheral, and the embassy singletons of
            // SPI1, PG11 (SCK) and PD7 (MOSI) only.
            for p in PORTS {
                assert!(!code.contains(p), "{} names an RF port outside the safe state: {code}", f.display());
            }
            for p in PERIPHERALS.iter().filter(|p| **p != "SPI1") {
                let hit = code.match_indices(p).any(|(i, _)| !code[i + p.len()..].starts_with(|c: char| c.is_ascii_digit()));
                assert!(!hit, "{} uses an RF peripheral other than SPI1: {code}", f.display());
            }
            for (i, _) in code.match_indices("peripherals::") {
                let rest: String = code[i + 13..].chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
                assert!(rest.is_empty() || ["SPI1", "PG11", "PD7"].contains(&rest.as_str()), "{} takes {rest}: {code}", f.display());
            }
            for (i, _) in code.match_indices("p.P") {
                let rest: String = code[i + 2..].chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
                assert!(["PG11", "PD7"].contains(&rest.as_str()), "{} claims pin {rest}: {code}", f.display());
            }
            for (i, _) in code.match_indices("p.SPI") {
                let rest: String = code[i + 2..].chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
                assert_eq!(rest, "SPI1", "{} claims {rest}: {code}", f.display());
            }
            // spi1.rs drives no pin: the latch pulses are the callers', through the safe state.
            for w in ["PB14", "PA_DAC_RESET", "(B, 14)", "safe::"] {
                assert!(!code.contains(w), "spi1.rs names {w}: {code}");
            }
            continue;
        }
        let allowed_ports = path.ends_with("board/common/src/safe.rs") || path.ends_with("crates/safety/src/safe_state.rs");
        if !allowed_ports {
            for p in PORTS {
                assert!(!code.contains(p), "{} names an RF port outside the safe state: {code}", f.display());
            }
        }
        for p in PERIPHERALS {
            let hit = code.match_indices(p).any(|(i, _)| !code[i + p.len()..].starts_with(|c: char| c.is_ascii_digit()));
            assert!(!hit, "{} uses an RF peripheral: {code}", f.display());
        }
        // Embassy pin singletons: `p.PXn` for a pin outside the allowed set.
        for (i, _) in code.match_indices("p.P") {
            let rest: String = code[i + 2..].chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
            let is_pin = rest.len() >= 3 && rest.as_bytes()[1].is_ascii_uppercase() && rest[2..].chars().all(|c| c.is_ascii_digit());
            if is_pin {
                assert!(PINS_ALLOWED.contains(&rest.as_str()), "{} claims pin {rest}: {code}", f.display());
            }
        }
    }
}

#[test]
fn rf_pins_move_only_through_the_safe_state_and_rf_path_s_fixed_functions() {
    // fw-m2's review of 65b86d0: safe::drive moves any pin to any level. It is private to
    // board/common (a call from another crate does not compile), and nothing outside safe.rs
    // names it. rf_path.rs (RF_PATH_TEST, measurement build) moves pins only through the
    // safe-state functions that each drive one fixed set: chain A's latch and output enable, the
    // T/R lines, one ATU strobe, and the TX path back to its safe levels (PB14 last); it never
    // names the PA DAC's RESET (PB14) or a DAC.
    const RF_PATH_CALLS: &[&str] = &["set_rf_path_test", "rf_path_chain_a_latch", "rf_path_chain_a_enabled", "rf_path_tr_lines", "rf_path_atu_strobe", "rf_path_tx_path_safe"];
    for (f, code) in code_lines() {
        let path = f.to_string_lossy();
        if !path.ends_with("board/common/src/safe.rs") {
            assert!(!code.contains("safe::drive") && !code.contains("pub fn drive("), "{} drives a pin outside the safe state: {code}", f.display());
        } else {
            assert!(!code.contains("pub fn drive(") && !code.contains("pub(crate) fn drive("), "safe::drive stays private: {code}");
        }
        if path.ends_with("board/app/src/rf_path.rs") {
            for w in ["PA_DAC_RESET", "PB14", "(B, 14)", "SPI2", "DAC"] {
                assert!(!code.contains(w), "rf_path.rs names {w}: {code}");
            }
            for (i, _) in code.match_indices("safe::") {
                let call: String = code[i + 6..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
                assert!(RF_PATH_CALLS.contains(&call.as_str()), "rf_path.rs calls safe::{call}: {code}");
            }
        }
    }
}

#[test]
fn gpio_registers_only_in_the_safe_state_console_and_fpga_and_rf_path_s_names_only_in_their_files() {
    // fw-m2's review of 2ccf1ec: (1) a GPIO register block moves any pin past the guards above
    // (a gap from before RF_PATH_TEST, in every file). `GPIO` + a port letter is named only in
    // board/common/src/safe.rs and console.rs (the console's PB6/PB7), and GPIOE in the FPGA
    // module (only_the_fpga_module_touches_gpioe). rf_path.rs takes nothing from pac, spi1.rs only
    // SPI1 (M4 S2-5).
    // (2) The safe state's pin functions of RF_PATH_TEST are named only in safe.rs and rf_path.rs.
    const RF_PATH_FNS: &[&str] = &["set_rf_path_test", "rf_path_chain_a_latch", "rf_path_chain_a_enabled", "rf_path_tr_lines", "rf_path_atu_strobe", "rf_path_tx_path_safe"];
    for (f, code) in code_lines() {
        let path = f.to_string_lossy();
        let safe_or_console = path.ends_with("board/common/src/safe.rs") || path.ends_with("board/common/src/console.rs");
        for (i, _) in code.match_indices("GPIO") {
            let port = code[i + 4..].chars().next().filter(|c| c.is_ascii_uppercase());
            if let Some(port) = port {
                let ok = safe_or_console || (port == 'E' && path.ends_with("board/app/src/fpga.rs"));
                assert!(ok, "{} names GPIO{port}: {code}", f.display());
            }
        }
        if path.ends_with("board/app/src/rf_path.rs") {
            // Since M4 S2-5 rf_path.rs reaches SPI1 only through spi1.rs: nothing from pac.
            assert!(!code.contains("GPIO") && !code.contains("gpio"), "rf_path.rs names a GPIO block: {code}");
            assert!(!code.contains("pac::"), "rf_path.rs takes from pac: {code}");
        }
        if path.ends_with("board/app/src/spi1.rs") {
            assert!(!code.contains("GPIO") && !code.contains("gpio"), "spi1.rs names a GPIO block: {code}");
            for (i, _) in code.match_indices("pac::") {
                assert!(code[i + 5..].starts_with("SPI1"), "spi1.rs takes from pac other than SPI1: {code}");
            }
        }
        if path.ends_with("board/app/src/pa_dac.rs") {
            for (i, _) in code.match_indices("pac::") {
                assert!(code[i + 5..].starts_with("SPI2"), "pa_dac.rs takes from pac other than SPI2: {code}");
            }
        }
        if !(path.ends_with("board/common/src/safe.rs") || path.ends_with("board/app/src/rf_path.rs") || path.ends_with("crates/layout/tests/forbidden.rs")) {
            for n in RF_PATH_FNS {
                assert!(!code.contains(n), "{} names {n}: {code}", f.display());
            }
        }
    }
}

#[test]
fn no_gpio_by_port_and_pin_from_outside_the_safe_state_crate_and_no_gpio_block_by_alias_pointer_or_address() {
    // fw-m2's review of e66f9e4: (1) a public function of the safe state that takes a port and pin
    // (input_pull_up, gpio_base) let any other crate move PB14 or a T/R line; every such function
    // is crate-private, so only board/common's own code calls them. (2) A GPIO block reached past
    // the name scan above: a `use ... as` alias of the PAC (only lib.rs's `pac` re-export), the
    // register type's from_ptr, or a raw GPIO address (GPIOA..GPIOK, 0x5802_0000..0x5802_2BFF).
    let safe = std::fs::read_to_string(firmware_root().join("board/common/src/safe.rs")).unwrap();
    let mut it = safe.split("pub fn ");
    it.next();
    for f in it {
        let params = &f[..f.find(')').unwrap()];
        assert!(!params.contains("Port"), "safe.rs has a public function by port and pin: pub fn {params})");
    }
    // The alias scan reads whole statements (a `use` block over several lines, `extern crate`):
    // any `use` or `extern crate` statement that names the PAC or its gpio module with an `as`.
    let mut text: std::collections::BTreeMap<PathBuf, String> = Default::default();
    for (f, code) in code_lines() {
        let t = text.entry(f).or_default();
        t.push_str(&code);
        t.push(' ');
    }
    for (f, t) in &text {
        let path = f.to_string_lossy();
        if path.ends_with("crates/layout/tests/forbidden.rs") {
            continue;
        }
        for st in t.split(';') {
            let st = st.split_whitespace().collect::<std::vec::Vec<_>>().join(" ");
            let st = st.trim_start_matches(['}', '{', ' ']);
            let stmt = st.starts_with("use ") || st.contains(" use ") || st.starts_with("pub use ") || st.contains("extern crate ");
            let names = st.contains("pac") || st.contains("gpio") || st.contains("Gpio");
            if stmt && names && st.contains(" as ") {
                assert!(path.ends_with("board/common/src/lib.rs") && st.ends_with("pub use stm32_metapac as pac"), "{} aliases the PAC: {st}", f.display());
            }
        }
    }
    for (f, code) in code_lines() {
        let path = f.to_string_lossy();
        if path.ends_with("crates/layout/tests/forbidden.rs") {
            continue;
        }
        assert!(!code.contains("from_ptr"), "{} makes a register block from a pointer: {code}", f.display());
        let raw = code.replace('_', "").to_ascii_lowercase();
        for a in ["0x58020", "0x58021", "0x58022"] {
            assert!(!raw.contains(a), "{} names a GPIO address: {code}", f.display());
        }
    }
}

#[test]
fn the_key_path_s_band_limits_are_set_only_with_the_measurement_cap_in_force() {
    // 0105 item 4: the measurement flag's power cap is a persistent C-3 power limit on every band,
    // held in the key path's band limits alone. Every setting of them in board code goes through
    // g7250_radio::mgmt::write::key_band_limits with the flag in force: a SET_CONFIG under the
    // flag (allowed in a session; it drops the arm) reset them to the uncapped persistent limits,
    // and measurement::sync, with the flag unchanged, did not set the cap again.
    let mut n = 0;
    for (f, code) in code_lines() {
        let path = f.to_string_lossy();
        if path.contains("/board/") && code.contains("set_band_limits(") {
            n += 1;
            assert!(code.contains("key_band_limits("), "{} sets the key path's band limits past the measurement cap: {code}", f.display());
        }
    }
    assert!(n >= 3, "the start, a management request and the flag's sync set them");
    // 0128 (a): the closed bands likewise, with the flag in force (50 MHz under the flag), and
    // the flag's sync sets them at a change of the flag, set or cleared.
    let mut m = 0;
    for (f, code) in code_lines() {
        let path = f.to_string_lossy();
        if path.contains("/board/") && code.contains("set_closed_bands(") {
            m += 1;
            assert!(code.contains("closed_bands(") && code.contains("flag"), "{} sets the key path's closed bands past closed_bands with the flag: {code}", f.display());
        }
    }
    // measurement::sync sets them once, after its match on flag_sync, for Set and Clear alike.
    let sync = std::fs::read_to_string(firmware_root().join("board/app/src/measurement.rs")).unwrap();
    assert_eq!(sync.matches("set_closed_bands(closed_bands(config, flag))").count(), 1, "measurement::sync sets the closed bands for the flag it settles on");
    assert!(sync.find("flag_sync(").unwrap() < sync.find("set_closed_bands(").unwrap());
    assert!(m >= 3, "the start, a management request and the flag's sync set them");
}

#[test]
fn a_measurement_command_is_synced_before_the_request_block_can_enter_a_fault() {
    // fw-m2's review of caa25f5: an accepted SET_MEASUREMENT_FLAG marks the server
    // (take_measurement_command) and flag_sync then applies it. A fault entered by
    // p2.sync_faults in the request block before that sync (TxCore::drop(Fault)) was undone: the
    // mark gave Set just after the fault entry (Annex P: cleared at every fault entry). The sync
    // runs directly after server.handle, before the block's first sync_faults.
    let net = std::fs::read_to_string(firmware_root().join("board/app/src/net.rs")).unwrap();
    let handle = net.find("server.handle((d.src_ip, d.src_port)").expect("the request block");
    let rest = &net[handle..];
    let sync = rest.find("crate::measurement::sync(p2, server").expect("a sync after server.handle");
    let fault = rest.find("p2.sync_faults(").expect("the request block's sync_faults");
    assert!(sync < fault, "measurement::sync runs after p2.sync_faults in the request block");
    let between = &rest[..sync];
    assert_eq!(between.matches(';').count(), 1, "directly after server.handle: {between}");
}

#[test]
fn a_test_state_ends_before_every_register_packet_once_a_session_runs() {
    // 0125 (a), M4 step 3 note: an RF_PATH_TEST test state ends at a session's start before any
    // arm write; an arm comes only in a register packet (P2::register_packet). net.rs hands
    // register packets to P2 in one place, and asks rf_path_end_if just before it.
    let net = std::fs::read_to_string(firmware_root().join("board/app/src/net.rs")).unwrap();
    assert_eq!(net.matches("p2.register_packet(").count(), 1, "one place hands register packets to P2");
    let at = net.find("p2.register_packet(").unwrap();
    let arm = net[..at].rfind("(crate::p2::S7250, None) =>").expect("the register port's arm");
    let before = &net[arm..at];
    assert!(before.contains("server.rf_path_end_if(p2.session.running(), crate::fault::now().active(), o)"), "rf_path_end_if before the register packet: {before}");
    assert_eq!(before.matches(';').count(), 1, "nothing else before the register packet: {before}");
}

#[test]
fn the_register_port_s_dispatch_only_reads_the_session() {
    // B4.5-a: a register (memory-mapped) packet never starts, takes over or feeds a session.
    // g7250_radio::regport holds the session shared, outside its tests, and never calls on_cnc
    // (its host tests: T-B4-04, T-B4-05, T-B4-13).
    let src = std::fs::read_to_string(firmware_root().join("crates/radio/src/regport.rs")).unwrap();
    let code = src.split("#[cfg(test)]").next().unwrap();
    assert!(code.contains("pub session: &'a Session,"), "Dispatch holds the session shared");
    assert!(!code.contains("mut Session") && !code.contains("on_cnc") && !code.contains("session.tick"), "regport changes no session");
}

#[test]
fn every_task_is_spawned_once() {
    // A task pool holds one task: a second spawn of the same task returns an error, and its
    // unwrap panics at start (fw-42b4f68 spawned tx_path twice, so it never got past start).
    let text = std::fs::read_to_string(firmware_root().join("board/app/src/main.rs")).unwrap();
    let mut seen: Vec<String> = Vec::new();
    for l in text.lines() {
        let l = l.trim();
        if l.starts_with("//") {
            continue;
        }
        if let Some(at) = l.find(".spawn(") {
            let rest = &l[at + ".spawn(".len()..];
            let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_' || *c == ':').collect();
            assert!(!seen.contains(&name), "task {name} spawned twice in main.rs");
            seen.push(name);
        }
    }
    assert!(seen.len() >= 4, "{seen:?}");
}

#[test]
fn vendored_embassy_keeps_time_patch() {
    let root = firmware_root().join("board");
    let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap();
    for p in ["vendor/embassy-stm32-0.6.0/src/time_driver/gp16.rs", "vendor/embassy-stm32-0.6.0/src/lib.rs"] {
        assert!(read(p).contains("G7250 PATCH (time-over-flash)"), "{p}");
    }
    // The application keeps its time over every operation; every operation goes through it.
    let main = read("app/src/main.rs");
    assert!(main.contains("flash::around_operation(keep_time)"));
    let flash = read("common/src/flash.rs");
    for call in ["flash_erase_from_ram(", "flash_program_from_ram("] {
        let calls: Vec<_> = flash.lines().filter(|l| l.contains(call) && !l.contains("fn ")).collect();
        assert!(calls.len() == 1 && calls[0].contains("masked(|s|"), "{calls:?}");
    }
}

/// B2.3 "during flash work" (0065; gate's terms on B2.3-ab; [HIS] HIS 80 F4-Q1): no FPGA bus
/// cycle open across an erase or a program. The flash hook (keep_time, run masked around every
/// operation: vendored_embassy_keeps_time_patch) first holds the bus; the hold acts only with the
/// gate open, ending any cycle as Bus::open does (CMD and STB to their inactive level, low by
/// fpga_gate::flash_hold_level_low, before their mode; D0-D7 to inputs after); with the gate closed
/// it touches nothing, so the MCU drives none of PE0-PE10.
#[test]
fn no_fpga_bus_cycle_is_open_across_flash_work_and_a_closed_gate_drives_none_of_pe0_pe10_b2_3() {
    let main = board_code("app/src/main.rs");
    assert_eq!(fn_body(&main, "fnkeep_time(op:&mutdynFnMut()){"), "{fpga::hold_for_flash();letm=g7250_safety::timekeep::begin(&mutDriverClock);op();g7250_safety::timekeep::end(&mutDriverClock,&m);}", "the hold first, before the operation");
    assert!(main.contains("flash::around_operation(keep_time)"));
    let fpga = board_code("app/src/fpga.rs");
    assert_eq!(fn_body(&fpga, "pubfnhold_for_flash(){"), "{ifletSome(p)=g7250_safety::fpga_gate::permit(){Bus::open(&p);}}", "only with the gate open");
    let open = fn_body(&fpga, "pubfnopen(p:&'pBusPermit)->Self{");
    let levels = open.find("b.set(CMD,!p.params.cmd_active_high);b.set(STB,!p.params.strobe_active_high);").expect("the strobes' inactive levels");
    let out = open.find("set_moder(n,Moder::OUTPUT)").expect("then their mode");
    let inputs = open.find("set_moder(n,Moder::INPUT)").expect("then D0-D7 released");
    assert!(levels < out && out < inputs, "levels, outputs, then D0-D7 to inputs");
    let mut calls = 0;
    for (f, code) in code_lines() {
        if code.contains("hold_for_flash()") && !code.contains("fn hold_for_flash") {
            calls += 1;
            assert!(f.ends_with("board/app/src/main.rs"), "{}: the hold is the flash hook's", f.display());
        }
    }
    assert_eq!(calls, 1);
}

/// B5.8 in the board (9ce407a0): P2::cnc ends a running session on a down link right after the
/// short-packet discard, before the High Priority order filter (hp_before_session) or the session
/// layer acts on the packet. The board is not host-tested; the sweep of 10 Dec (B1: the call
/// removed) survived every host test, so the order is checked here as text.
#[test]
fn p2_cnc_ends_the_session_on_a_down_link_before_the_packet_acts_b5_8() {
    let p2 = board_code("app/src/p2.rs");
    // Bounded at cnc's closing brace (fw-m2's N1): a call moved into a later function fails.
    let body = fn_body(&p2, "pubfncnc(&mutself,chip:&mutChip,from:Addr,kind:CnC,p:&[u8],now:u64)");
    let short = body.find("ifself.session.discard_short(kind,p){return;}").expect("the short-packet discard");
    let end = body.find("self.end_if_link_down(chip,now);").expect("the end on a down link");
    let hp = body.find("hp_before_session(").expect("the High Priority order filter");
    let on_cnc = body.find("self.session.on_cnc(").expect("the session layer");
    assert!(short < end && end < hp && hp < on_cnc, "discard, end on a down link, then the filter and the session layer");
    assert_eq!(fn_body(&p2, "fnend_if_link_down(&mutself,chip:&mutChip,now:u64){"), "{if!self.link_ok&&letSome(e)=self.session.end_on_link_down(){self.events(chip,&[e],now);}}");
    assert_eq!(p2.matches("end_on_link_down(").count(), 1, "one caller, end_if_link_down");
    // Gate review 166 F1 on 6e2488be (0132): the safety tick (tick_key, then tick_limits) runs from
    // any check, before the pass's p2.tick after a CH394 reset; tick_key ends a running session on
    // the down link before anything of it or of tick_limits sends.
    let key = fn_body(&p2, "pubfntick_key(&mutself,chip:&mutChip,now:u64){");
    assert!(key.starts_with("{self.end_if_link_down(chip,now);"), "tick_key starts with the end on a down link: {key}");
    assert_eq!(p2.matches("self.end_if_link_down(chip,now);").count(), 3, "cnc, tick_key and end_for_chip_reset (before a CH394 reset)");
    // tick_limits runs only after tick_key, at the pass's sites and in read_hp_drained.
    let net = board_code("app/src/net.rs");
    assert_eq!(net.matches("p2.tick_limits(").count(), net.matches("p2.tick_key(").count());
}

/// The board-only rows of the re-audit (.work's reaudit-built-untested, 7-8 Dec) that are order or
/// presence in board code, pinned as text (openg7250, 10 Dec); the rest (flash and watchdog timing,
/// CH394 behaviour) stay bench rows. Each reads one board file with its whitespace removed.
fn board_code(file: &str) -> String {
    code_of(&std::fs::read_to_string(firmware_root().join("board").join(file)).unwrap())
}

/// Code only, whitespace removed: each line's comment cut off, so that a comment never satisfies
/// a check. String-aware (fw-m2's D1 on d27e217a): a "//" inside a string literal is kept, and a
/// string may run over lines (its escapes, \" included, are followed). A character literal '"'
/// would confuse it; the board files hold none (a test below checks).
fn code_of(src: &str) -> String {
    let mut out = String::new();
    let (mut in_str, mut esc) = (false, false);
    for line in src.lines() {
        let mut chars = line.chars().peekable();
        while let Some(c) = chars.next() {
            if in_str {
                if esc {
                    esc = false;
                } else if c == '\\' {
                    esc = true;
                } else if c == '"' {
                    in_str = false;
                }
            } else if c == '/' && chars.peek() == Some(&'/') {
                break;
            } else if c == '"' {
                in_str = true;
            }
            if !c.is_whitespace() {
                out.push(c);
            }
        }
        // A backslash at the line's end continues the string; the escape ends with the line.
        esc = false;
    }
    out
}

/// The block that opens at the first '{' at or after `from` in whitespace-free code (code_of), up
/// to its matching '}' (fw-m2's N1 on 58b33fc3: a check bounded at the file's end would pass a
/// call moved into a later function). Braces inside string literals do not count (fw-m2's D1 on
/// d27e217a), so a format string never shifts the match.
fn block_at(code: &str, from: usize) -> &str {
    let open = from + code[from..].find('{').expect("a block");
    let (mut depth, mut in_str, mut esc) = (0usize, false, false);
    for (i, c) in code[open..].char_indices() {
        if in_str {
            if esc {
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == '"' {
                in_str = false;
            }
            continue;
        }
        match c {
            '"' => in_str = true,
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return &code[open..open + i + 1];
                }
            }
            _ => {}
        }
    }
    panic!("no closing brace for the block at {open}");
}

/// The body of the function whose signature (whitespace-free) starts with `sig`.
fn fn_body<'a>(code: &'a str, sig: &str) -> &'a str {
    block_at(code, code.find(sig).unwrap_or_else(|| panic!("{sig}")))
}

#[test]
fn block_at_ends_at_the_matching_brace_and_not_at_the_file_s_end() {
    let code = "fna(){if x{y();}format!(\"{}\",z);}fnb(){later();}";
    assert_eq!(fn_body(code, "fna("), "{if x{y();}format!(\"{}\",z);}");
    assert!(!fn_body(code, "fna(").contains("later()"), "a later function is outside");
}

#[test]
fn board_code_and_block_at_read_strings_whole_d1() {
    // fw-m2's D1 on d27e217a: a "//" or a lone brace inside a string literal is no comment and
    // no block edge; a string may run over two lines; an escaped quote stays inside it.
    let src = "fn a() { // a comment\n    let u = \"http://x { y\";\n    log(\"two\n lines // kept\", \"q\\\" }\");\n    end(); // cut\n}\nfn b() { later(); }\n";
    let code = code_of(src);
    assert_eq!(code, "fna(){letu=\"http://x{y\";log(\"twolines//kept\",\"q\\\"}\");end();}fnb(){later();}");
    let a = fn_body(&code, "fna(");
    assert!(a.ends_with("end();}") && !a.contains("later()"), "{a}");
    // What code_of does not follow, refused in the board files it reads (fw-m2's D3 on
    // dc502c27): a character literal '"', '{' or '}', a raw string r"..." or r#"..."#, and a block
    // comment. None is there today; one added later fails here first.
    for f in ["app/src/net.rs", "app/src/p2.rs", "app/src/main.rs", "app/src/once.rs", "common/src/flash.rs"] {
        let s = std::fs::read_to_string(firmware_root().join("board").join(f)).unwrap();
        for bad in ["'\"'", "'\\\"'", "'{'", "'}'", "r\"", "r#\"", "/*"] {
            let hit = s.match_indices(bad).any(|(i, _)| !bad.starts_with('r') || !s[..i].ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_'));
            assert!(!hit, "{f}: {bad} (code_of does not follow it)");
        }
    }
}

/// B2.3-q: read_1027 (read_hp's 1027 part) counts a High Priority datagram (GET_STATS hp_rx)
/// right after it is read from 1027, before the P2 handler acts on it, so every datagram read is
/// counted, acted on or not.
#[test]
fn read_hp_counts_each_datagram_right_after_its_read_before_it_acts_b2_3_q() {
    let net = board_code("app/src/net.rs");
    let body = fn_body(&net, "fnread_1027(");
    let recv = body.find("chip.udp_recv_tail(crate::p2::S1027,&mutrx[..want],tail_at,tail)").expect("the read of 1027, byte 1443 alone with P-RF-4 (0101)");
    let count = body.find("*hp_rx+=1;").expect("the count");
    let act = body.find("p2.cnc(chip,").expect("the P2 handler");
    assert!(recv < count && count < act, "read, count, then act");
    assert_eq!(net.matches("*hp_rx+=1;").count(), 1, "counted in one place");
}

/// B2.3-t: a management request's store writes (its effects) come before its reply is sent, and
/// the reply's time is noted after the send (A1.6: stored before it counts; 0069).
#[test]
fn a_management_request_s_store_writes_come_before_its_reply_b2_3_t() {
    let all = board_code("app/src/net.rs");
    let net = fn_body(&all, "pubasyncfnrun(");
    // The request's own block: from its read of socket 7 to that block's closing brace.
    let at = net.find("ifletOk(Some(d))=chip.udp_recv(SOCK_MGMT,&mutmrx)").expect("the management read");
    let req = block_at(net, at);
    let effects = req.find("foreinserver.take_effects(){").expect("the effects loop in the request's block");
    let reply = req.find("chip.udp_send(SOCK_MGMT,d.src_ip,d.src_port,&mtx[..n])").expect("the management reply in it");
    let sent = req.find("server.reply_sent((d.src_ip,d.src_port),").expect("the reply's time in it");
    assert!(effects < reply && reply < sent, "effects, reply, then its time");
    assert_eq!(all.matches("server.take_effects()").count(), 1);
    assert_eq!(all.matches("chip.udp_send(SOCK_MGMT,d.src_ip,d.src_port,").count(), 1, "one management reply");
}

/// T-A1-71 (A1.11; 0048, 0049): after a successful probe the radio sends the announcements, and
/// only then answers discovery and IDENTIFY on the link-local address (fw-m2's G4 on the A1 gap
/// list). The probe and announcement timing is the host's (ipv4ll's t_a1_70 tests); the order is
/// the board's: claim_link_local returns only from the claim's Claimed (after the last
/// announcement, which has left the chip before the address is set) or from the unprobed path
/// (T-A1-76), no socket opens inside it or inside configure, and the P2 and management sockets
/// open only after it returns (relink; the start-up configure in run). Socket 0's other opens are
/// pinned by D2's check.
#[test]
fn link_local_answers_only_after_its_probe_and_announcements_t_a1_71() {
    let all = board_code("app/src/net.rs");
    let claim = fn_body(&all, "asyncfnclaim_link_local(");
    assert_eq!(claim.matches("returnc;").count(), 2, "two ways out of the claim");
    let claimed = block_at(claim, claim.find("ipv4ll::Action::Claimed(c)=>{").expect("the claim's Claimed arm"));
    let close = claimed.find("close_sent(chip,0).await;").expect("the last announcement has left");
    let set = claimed.find("chip.set_ip(c.ip,c.mask,c.gateway)").expect("the address set");
    let ret = claimed.find("returnc;").expect("returned from Claimed");
    assert!(close < set && set < ret, "announced, address set, then returned");
    let unprobed = block_at(claim, claim.find("ifletErr(e)=open{").expect("the unprobed path (T-A1-76)"));
    assert!(unprobed.contains("unprobed(c.ip);") && unprobed.contains("returnc;"), "the unprobed path says so and returns");
    let configure = fn_body(&all, "asyncfnconfigure(");
    for (name, body) in [("claim_link_local", claim), ("configure", configure)] {
        assert!(!body.contains("P2::open(") && !body.contains("udp_open(SOCK_MGMT,m::PORT)"), "{name} opens no P2 or management socket");
    }
    let close_mgmt = configure.find("close_sent(chip,SOCK_MGMT).await;").expect("the management socket closed before the claim");
    assert!(close_mgmt < configure.find("claim_link_local(chip,claim).await").expect("configure's claim"));
    let relink = fn_body(&all, "asyncfnrelink(");
    let c = relink.find("claim_link_local(chip,claim).await").expect("relink's claim");
    assert!(c < relink.find("crate::p2::P2::open(chip)").expect("relink's P2 open"));
    assert!(c < relink.find("chip.udp_open(SOCK_MGMT,m::PORT)").expect("relink's management open"));
    let run = fn_body(&all, "pubasyncfnrun(");
    let start = run.find("configure(&mutchip,mac,start_cfg,&mutclaim).await").expect("the start-up configure");
    assert!(start < run.find("crate::p2::P2::open(&mutchip)").expect("the first P2 open"));
    assert!(start < run.find("chip.udp_open(SOCK_MGMT,m::PORT)").expect("the first management open"));
    // fw-m2's N1 on 1264299c: configure is called at start-up and at three more sites (Set IP,
    // SET_CONFIG's network change, the C-4 fall-back); each of those closes every socket first
    // and opens P2 and the management port only after configure (with its claim) returns.
    let sites: Vec<usize> = run.match_indices("configure(&mutchip,mac,").map(|(i, _)| i).collect();
    assert_eq!(sites.len(), 4, "start-up and three re-addressings");
    assert_eq!(sites[0], start, "the first is the start-up one");
    let reopen = "ifcrate::p2::P2::open(&mutchip).is_err()||chip.udp_open(SOCK_MGMT,m::PORT).is_err(){";
    for (k, &at) in sites.iter().enumerate().skip(1) {
        let before = &run[sites[k - 1]..at];
        let close = before.rfind("close_all(&mutchip).await;").expect("close_all before the re-addressing");
        assert!(!before[close..].contains("P2::open(") && !before[close..].contains("udp_open(SOCK_MGMT,m::PORT)"), "site {k}: nothing reopened between close_all and configure");
        let end = sites.get(k + 1).copied().unwrap_or(run.len());
        let after = &run[at..end];
        let open = after.find(reopen).expect("the reopen after configure");
        assert!(!after[..open].contains("P2::open(") && !after[..open].contains("udp_open(SOCK_MGMT,m::PORT)"), "site {k}: the reopen is the first open after configure");
    }
}

/// T-A1-38: a commanded reset or a SET_CONFIG while armed unkeys and drops the arm before the
/// reply, and the pushes of that (TX_STATE from sync_tx_state, TX_ARM_STATE) leave before the
/// reply: disarm_with flushes them, and one still within B9.4's 1 ms of the last event packet
/// goes after a 1 ms wait, before the management reply's send.
#[test]
fn an_unkey_before_a_management_reply_pushes_its_registers_before_the_reply_t_a1_38() {
    let p2 = board_code("app/src/p2.rs");
    let disarm = fn_body(&p2, "pubfndisarm_with(");
    let arm = disarm.find("self.event(&[(regmap::addr::TX_ARM_STATE,").expect("TX_ARM_STATE pushed");
    let state = disarm.find("self.sync_tx_state(chip,now);").expect("TX_STATE pushed");
    let flush = disarm.find("self.flush_events(chip,now);").expect("disarm_with flushes");
    assert!(arm < flush && state < flush, "both added, then flushed");
    assert!(fn_body(&p2, "fnsync_tx_state(").contains("self.event(&[(regmap::addr::TX_STATE,"), "sync_tx_state pushes TX_STATE");
    // P2::event: the push only with a register destination, as each caller had it inline.
    assert_eq!(fn_body(&p2, "fnevent(&mutself,pairs:&[Pair]){"), "{ifself.session.register_destination().is_some(){self.event_batch.add(pairs);}}");
    assert!(fn_body(&p2, "pubfnflush_before_reply(").contains("self.flush_events(chip,now);"));
    let net = board_code("app/src/net.rs");
    let run = fn_body(&net, "pubasyncfnrun(");
    let disarmed = run.find("p2.disarm_for_maintenance(&mutchip,crate::now_ms());").expect("the unkey before flash work");
    // 0152 (a): keyed beside a DUC stream the 1 ms is waited out with checks (read_hp), else slept.
    let wait = run.find("ifp2.events_waiting(){ifp2.keyed_beside_duc(){letuntil=crate::now()+embassy_time::Duration::from_millis(1);whilecrate::now()<until{read_hp(&mutchip,p2,&mutrx,&mutheld,&muthp_rx,&mutsteps);}}else{letuntil=crate::now()+Duration::from_millis(1);Timer::at(sleep_bound(p2,until)).await;whilecrate::now()<until{check_ticked(&mutchip,p2,&mutrx,&muthp_rx,&mutsteps);}}p2.flush_before_reply(&mutchip,crate::now_ms());}").expect("the 1 ms wait and the flush");
    let reply = run.find("chip.udp_send(SOCK_MGMT,d.src_ip,d.src_port,&mtx[..n])").expect("the management reply");
    assert!(disarmed < wait && wait < reply, "unkey, its pushes, then the reply");
    assert_eq!(run.matches("chip.udp_send(SOCK_MGMT,d.src_ip,d.src_port,&mtx[..n])").count(), 1, "one reply send");
}

/// A1.9 steps 2-5 on the board (fw-m2's G1, G2, B1 and T1 on 18f98451; spec 976e69e1): a
/// commanded reset accepted while RF is not gone holds its reply before the reply's send and takes
/// the reset out of `after`; the wait runs a pass every ms; at RF gone the held reply goes out,
/// then 20 ms, then RF gone is judged again right before the reset (a key started meanwhile is
/// unkeyed and waited for); a refusal ends the reset; RF gone counts the key run and both keyed
/// states; arms get MAINTENANCE while a reset is under way.
#[test]
fn a_commanded_reset_holds_its_reply_until_rf_gone_and_judges_it_again_before_the_reset_t_a1_29() {
    let gone = "crate::rf_gone_for_reset(p2.key.keyed().is_some()||p2.tx.keyed().is_some())";
    let net = board_code("app/src/net.rs");
    let run = fn_body(&net, "pubasyncfnrun(");
    // The hold, in the request block, before the one reply send.
    let handle = run.find("server.handle((d.src_ip,d.src_port)").expect("the request block");
    let flag = handle + run[handle..].find("p2.reset_under_way=server.reset_under_way();").expect("the reset flag after a request");
    let cond = run.find(&format!("&&!{gone}{{server.hold_reset_reply((d.src_ip,d.src_port));")).expect("the hold, on RF not gone");
    let hold = block_at(run, cond);
    for step in ["reset_wait=Some((r,crate::now_ms(),false));", "reply=None;", "after.retain(|l|!matches!(l,Later::Reset(_)));"] {
        assert!(hold.contains(step), "the hold block: {step}");
    }
    let reply = run.find("chip.udp_send(SOCK_MGMT,d.src_ip,d.src_port,&mtx[..n])").expect("the management reply");
    assert!(handle < flag && flag < cond && cond < reply, "request, flag, hold, then the reply send");
    // The wait, judged at each pass.
    let at = run.find("ifletSome((reason,since,replied))=reset_wait").expect("the wait");
    let wait = block_at(run, at);
    let release = wait.find("server.release_reset_reply(&mutmtx)").expect("the held reply released");
    let settle = wait.find("crate::after_ms(20).await;").expect("20 ms for the reply");
    let again = wait.find(&format!("if{gone}{{steps_before_reset(&mutsteps,&printed_steps,p2);crate::safe_reset(mgmt,reason);}}")).expect("RF gone judged again right before the reset");
    let rewait = wait.find("p2.disarm_for_maintenance(&mutchip,now);").expect("a key started meanwhile unkeyed");
    let anew = wait.find("reset_wait=Some((reason,now,true));").expect("waited for anew, the reply out");
    assert!(release < settle && settle < again && again < rewait && rewait < anew, "release, 20 ms, judge again, else unkey and wait");
    let refuse = wait.find("letrefused=server.refuse_reset(now,&mutmtx);p2.reset_under_way=server.reset_under_way();").expect("a refusal ends the reset and the arm block");
    assert!(wait[refuse..].contains("ifletSome((to,n))=refused{"), "the 59 sent only when a reply was held");
    assert!(run.contains("letdue=ifreset_wait.is_some(){due.min(now+1)}else{due};"), "a pass every ms while waiting");
    assert_eq!(run.matches("crate::safe_reset(mgmt,reason);").count(), 2, "the wait and the unheld reset of `after` only");
    // RF gone counts the unkey run, the RF off owed, the key run and both keyed states.
    let main = board_code("app/src/main.rs");
    let f = fn_body(&main, "pubfnrf_gone_for_reset(keyed:bool)");
    for part in ["unkey_run(|u|(u.pending(),u.rf_off_owed()))", "KEY_RUN.borrow(cs).get().pending()", "g7250_radio::mgmt::rf_gone_for_reset(pending,owed,key_run,keyed)"] {
        assert!(f.contains(part), "rf_gone_for_reset: {part}");
    }
    assert_eq!(net.matches("crate::rf_gone_for_reset(").count(), net.matches(gone).count() + 1, "every call passes both keyed states (one through `keyed`)");
    assert!(run.contains("letkeyed=p2.key.keyed().is_some()||p2.tx.keyed().is_some();"));
    // Arms get MAINTENANCE while a reset is under way (spec 976e69e1).
    let p2 = board_code("app/src/p2.rs");
    assert!(fn_body(&p2, "fnarm_ctx(").contains("maintenance:g7250_radio::mgmt::arm_maintenance(self.update_in_progress,self.trial,self.reset_under_way),"));
}

/// T-A1-30: a C-3 change while armed and keyed unkeys and drops the arm, applies the limit and
/// then replies: the key path and the persistent limit registers get the new configuration
/// before the management reply's send.
#[test]
fn a_c3_change_applies_its_limits_before_the_reply_t_a1_30() {
    let net = board_code("app/src/net.rs");
    let run = fn_body(&net, "pubasyncfnrun(");
    let disarmed = run.find("p2.disarm_for_maintenance(&mutchip,crate::now_ms());").expect("the unkey before flash work");
    let reply = run.find("chip.udp_send(SOCK_MGMT,d.src_ip,d.src_port,&mtx[..n])").expect("the management reply");
    for call in [
        "p2.key.set_region(crate::mgmt_init::region_from_config(&mgmt.config));",
        "p2.key.set_closed_bands(g7250_radio::mgmt::write::closed_bands(&mgmt.config,flag));",
        "p2.key.set_band_limits(g7250_radio::mgmt::write::key_band_limits(&mgmt.config,flag));",
        "p2.regs.set_persistent_tx_time(g7250_radio::record::max_tx_time_ms(&mgmt.config));",
        "p2.regs.set_persistent_fwd_power(g7250_radio::record::band_limits_mw(&mgmt.config));",
    ] {
        // Once at start-up, once for a management request.
        assert_eq!(run.matches(call).count(), 2, "{call} twice in run");
        let at = disarmed + run[disarmed..].find(call).expect("after the unkey");
        assert!(at < reply, "{call} before the reply");
        assert!(!run[reply..].contains(call), "{call} not again after the reply");
    }
}

/// B2.3-ad: the update trial's limit and the stager's abandonment are looked at in the pass before
/// the management socket is read, so a queued request never comes before them.
#[test]
fn the_trial_limit_and_the_abandonment_come_before_the_management_read_b2_3_ad() {
    let all = board_code("app/src/net.rs");
    let run = fn_body(&all, "pubasyncfnrun(");
    // The pass: the loop block that starts with pass_start, to its closing brace.
    let pass = block_at(run, run.find("loop{crate::wakes::net_busy_stop();embassy_futures::yield_now().await;letpass_start=crate::now();crate::wakes::net_busy_start();").expect("the pass loop"));
    let limit = pass.find("crate::trial_limit();").expect("the trial limit in the pass");
    let abandon = pass.find("mgmt.update.stager.abandoned(").expect("the abandonment in the pass");
    let read = pass.find("ifletOk(Some(d))=chip.udp_recv(SOCK_MGMT,&mutmrx){").expect("the management read in the pass");
    assert!(limit < read && abandon < read, "both before the read");
}

/// B3.1-a: socket 0 (port 1024, discovery) stays open while running: it is closed only by the
/// link-local probe (claim_link_local, twice) and by close_all on re-addressing, and every CLOSE
/// goes through close_sent (HIS 40).
#[test]
fn socket_0_is_closed_only_by_the_probe_and_close_all_b3_1_a() {
    let mut udp_close = 0;
    for f in ["app/src/net.rs", "app/src/p2.rs", "app/src/main.rs"] {
        udp_close += board_code(f).matches("udp_close(").count();
    }
    let net = board_code("app/src/net.rs");
    assert_eq!(udp_close, 1, "one CLOSE in the app, in close_sent");
    assert!(fn_body(&net, "asyncfnclose_sent(").contains("chip.udp_close(n)"), "the CLOSE is close_sent's");
    assert_eq!(net.matches("close_sent(chip,0)").count(), 2, "socket 0 by name: the probe's two");
    assert_eq!(fn_body(&net, "asyncfnclaim_link_local(").matches("close_sent(chip,0)").count(), 2, "both in claim_link_local");
    // fw-m2's D2 on d27e217a: an open closes first, so socket 0's opens are pinned too.
    // macraw_open (socket 0 in MACRAW): only in claim_link_local.
    let mut macraw = 0;
    for f in ["app/src/net.rs", "app/src/p2.rs", "app/src/main.rs"] {
        macraw += board_code(f).matches("macraw_open(").count();
    }
    assert_eq!(macraw, 1, "one macraw_open in the app");
    assert_eq!(fn_body(&net, "asyncfnclaim_link_local(").matches("chip.macraw_open()").count(), 1, "in claim_link_local");
    // P2::open (socket 0 with the other P2 sockets) stands only where every socket is closed:
    // after reset_chip in recover_chip, after close_all in relink, and in run once at bring-up
    // (before the pass loop) and otherwise each after a close_all since the previous one.
    const OPEN: &str = "crate::p2::P2::open(";
    assert_eq!(net.matches(OPEN).count(), 6, "six P2::open in net.rs");
    let rec = fn_body(&net, "asyncfnrecover_chip(");
    assert!(rec.find("reset_chip(chip).await;").is_some_and(|r| rec.find(OPEN).is_some_and(|o| r < o)), "recover_chip: after the reset");
    let rel = fn_body(&net, "asyncfnrelink(");
    assert!(rel.find("close_all(chip).await;").is_some_and(|c| rel.find(OPEN).is_some_and(|o| c < o)), "relink: after close_all");
    let run = fn_body(&net, "pubasyncfnrun(");
    let opens: Vec<usize> = run.match_indices(OPEN).map(|(i, _)| i).collect();
    assert_eq!(opens.len(), 4, "four in run");
    let pass = run.find("loop{crate::wakes::net_busy_stop();embassy_futures::yield_now().await;letpass_start=crate::now();crate::wakes::net_busy_start();").expect("the pass loop");
    assert!(opens[0] < pass, "the first at bring-up, before the pass loop");
    for w in opens.windows(2) {
        assert!(run[w[0]..w[1]].contains("close_all(&mutchip).await;"), "every later P2::open after a close_all since the previous one");
    }
}

/// B3.9-d: an accepted Set IP is logged with its address and the sender, "Set IP <ip> from
/// <ip>:<port>" (T-B3-25).
#[test]
fn an_accepted_set_ip_is_logged_with_the_sender_b3_9_d() {
    let all = board_code("app/src/net.rs");
    let run = fn_body(&all, "pubasyncfnrun(");
    assert_eq!(run.matches("server.log.push(now,format_args!(\"SetIP{}from{}:{}\",ip_str(ip).as_str(),ip_str(d.src_ip).as_str(),d.src_port));").count(), 1, "in the net task");
}

/// B2.3-y: during flash work the RAM wait loop feeds the IWDG at every poll up to the limit, and
/// past it no more (fw-m2's F-T1; 0081): the feed and the limit test sit together under !gave_up
/// inside the BSY loop. Each feed is followed by its record for wdg_gap_max_ms. The limit is on
/// the cycle counter and on the polls (g7250_safety::flash_wait; gate 571 N2).
#[test]
fn the_flash_wait_feeds_the_watchdog_up_to_the_limit_only_b2_3_y() {
    let flash = board_code("common/src/flash.rs");
    // The BSY loop's own block, to its closing brace.
    let in_loop = block_at(&flash, flash.find("whilesr&SR_BUSY!=0{").expect("the BSY loop"));
    assert!(in_loop.contains("if!gave_up{wr(IWDG1_KRas*mutu32,0xAAAA);iwdg_refreshed(rd(DWT_CYCCNTas*constu32));polls=polls.saturating_add(1);gave_up=g7250_safety::flash_wait::gave_up(rd(DWT_CYCCNTas*constu32).wrapping_sub(t0),polls,LIMIT_CYCLES);}"), "the feed, the poll count and the limit under !gave_up");
    // Gate 571 N2: the limit counts polls too, so a stopped cycle counter still gives up; the
    // count starts at 0 for each operation and moves only in the loop, before the give-up.
    let body = fn_body(&flash, "unsafefnwait_and_lock(");
    assert_eq!(body.matches("letmutpolls:u32=0;").count(), 1, "one poll count, from 0");
    assert_eq!(body.matches("polls=").count(), 1, "counted only under !gave_up");
    assert_eq!(in_loop.matches("wr(IWDG1_KR").count(), 1, "one feed in the loop");
}

/// once.rs's two allows of clippy::mut_from_ref (openg7250, 10 Dec) stand only on Once::init and
/// Once::init_in_place, and each is sound as argued there: the value is in an UnsafeCell, and the
/// function's first statement is the one-shot guard (taken.swap, a stop on a second call) before
/// any access to the cell. No other mut_from_ref allow in the board.
#[test]
fn once_hands_out_its_mut_reference_once_from_an_unsafe_cell() {
    let once = board_code("app/src/once.rs");
    assert!(once.contains("pubstructOnce<T>{taken:AtomicBool,v:UnsafeCell<MaybeUninit<T>>,}"), "the value in an UnsafeCell");
    const GUARD: &str = "ifself.taken.swap(true,Ordering::AcqRel){panic!();}";
    for sig in ["#[allow(clippy::mut_from_ref)]pubfninit(&'staticself,v:T)->&'staticmutT", "#[allow(clippy::mut_from_ref)]pubunsafefninit_in_place(&'staticself,fill:implFnOnce(*mutT))->&'staticmutT"] {
        let body = fn_body(&once, sig);
        assert!(body.starts_with(&format!("{{{GUARD}")), "{sig}: the guard first: {body}");
        let cell = body.find("self.v.get()").expect("the cell");
        assert!(body.find(GUARD).is_some_and(|g| g < cell), "{sig}: the guard before the cell");
        assert_eq!(body.matches("self.v.get()").count(), 1, "{sig}: one access");
    }
    // Every .rs of the board workspace and the host crates (files() skips vendored code).
    let mut all = Vec::new();
    files(&firmware_root().join("board"), &mut all);
    files(&firmware_root().join("crates"), &mut all);
    let allows: usize = all.iter().filter(|f| f.extension().is_some_and(|e| e == "rs")).map(|f| code_of(&std::fs::read_to_string(f).unwrap()).matches("clippy::mut_from_ref").count()).sum();
    assert_eq!(allows, 2, "the two allows of once.rs, no other");
    assert_eq!(once.matches("#[allow(clippy::mut_from_ref)]").count(), 2);
}

/// The console's load line (mgmt::LoadReport) costs the net loop time on the pass that prints it
/// (openg7250's (p3), 10 Dec; 0054): it prints only on a pass that handled nothing or on a busy
/// pass's tail, every mgmt::BUSY_TAIL_MS (after the handled branch, whose other busy passes end
/// by continue; emu's T-B10-55 run on 1c2f46b2: a stream that kept every pass busy left the load
/// line and the management requests out), inside the span idle_pass_max_us measures (from the
/// tail's start on a busy pass), and only once the console is buffered (set before main's first
/// await after the net task is spawned, so the net task never runs on a blocking console).
#[test]
fn the_load_line_prints_on_an_idle_pass_inside_its_measured_span_on_a_buffered_console_0054() {
    let root = firmware_root().join("board/app/src");
    let net = std::fs::read_to_string(root.join("net.rs")).unwrap();
    const PRINT: &str = "load_line(&mut chip, p2, &mut rx, &mut held, &mut hp_rx, &mut steps, &server.stats);";
    assert_eq!(net.matches("LoadReport(").count(), 1, "one load line");
    assert_eq!(net.matches("load_line(&mut chip").count(), 1, "printed at one place");
    // 0152 (a): formatted in parts into one buffer, a check between the parts keyed beside a DUC
    // stream, then written whole (the same bytes as one println!, no other line inside it).
    let code = board_code("app/src/net.rs");
    let body = fn_body(&code, "fnload_line(");
    assert!(body.contains("whilefrom<LOAD_FIELDS{let_=LoadReport(stats).write_part(&mutline,from,from+LOAD_PART_FIELDS);from+=LOAD_PART_FIELDS;iffrom<LOAD_FIELDS&&p2.keyed_beside_duc(){read_hp(chip,p2,rx,held,hp_rx,steps);}}"), "{body}");
    assert!(body.ends_with("g7250_board::console::write_bytes(&line.b[..line.n]);g7250_board::console::write_bytes(b\"\\r\\n\");}"), "{body}");
    let print = net.find(PRINT).expect("the load line's println");
    let handled = net[..print].rfind("if handled {").expect("the handled branch before it");
    let branch_end = handled + net[handled..].find("\n                }").expect("its end");
    assert!(net[handled..branch_end].contains("if !g7250_radio::mgmt::busy_tail_due(busy_tail_ms, now) {\n                        continue;\n                    }"), "the handled branch ends the pass unless its tail is due");
    assert!(net[..handled].ends_with("let tail_start = "), "the tail measured from its start");
    assert!(net[handled..branch_end].ends_with("busy_tail_ms = Some(now);\n                    crate::now()"), "a busy pass's tail starts here");
    assert!(net[branch_end..].starts_with("\n                } else {\n                    pass_start\n                };"), "an idle pass's from the pass's start");
    assert!(net[branch_end..].find("if let Ok(Some(d)) = chip.udp_recv(SOCK_MGMT, &mut mrx) {").is_some(), "the management socket in the tail");
    assert!(branch_end < print, "the load line is not in the handled branch");
    let measured = net.find("idle_pass_max_us = idle_pass_max_us.max(tail_us);").expect("the idle pass measured");
    assert!(net[..measured].ends_with("let tail_us = crate::since(tail_start).as_micros();\n                "), "from the tail's start");
    // The long-pass line (mgmt::LongPass) after the measurement: a print only at a new maximum
    // over 10 ms, so at most a few in a run, outside the span it reports.
    assert!(net[measured..].starts_with("idle_pass_max_us = idle_pass_max_us.max(tail_us);\n                pass_end(g7250_radio::mgmt::PassKind::Tail, tail_us);"));
    assert!(print < measured, "the load line inside the measured idle pass");
    let sleep = measured + net[measured..].find("embassy_futures::yield_now().await;").expect("the idle sleep after it");
    assert!(!net[measured..sleep].contains("println!"), "nothing printed after the measurement, before the sleep");
    let main = std::fs::read_to_string(root.join("main.rs")).unwrap();
    let spawn = main.find("spawner.spawn(net::run(").expect("the net task spawned");
    let buffered = main.find("console::set_buffered(true);").expect("the console buffered");
    assert!(spawn < buffered, "spawned, then buffered, in main's one stretch");
    assert!(!main[spawn..buffered].contains(".await"), "no await between: the net task's first pass sees a buffered console");
    assert_eq!(main.matches("console::set_buffered(").count(), 1, "buffered once, never unbuffered again by main");
}

/// After a CH394 software reset the session ends before anything more goes to the owner (fw-m4 on
/// 0132; [HIS] HIS 40 `1cc7d87e`): net.rs takes the link as down (chip_reset_link_down) at the top
/// of every pass, right after recover_chip, and right before every p2.tick (status packets,
/// pushes, DDC0); the flag is taken nowhere else. The board loop is not host-tested, so its order
/// is checked here as text.
#[test]
fn after_a_ch394_reset_the_session_ends_before_any_send_0132() {
    const CHECK: &str = "chip_reset_link_down(p2, &mut last_link);";
    let net = std::fs::read_to_string(firmware_root().join("board/app/src/net.rs")).unwrap();
    let lines: Vec<&str> = net.lines().map(str::trim).collect();
    let code = |i: usize| !lines[i].is_empty() && !lines[i].starts_with("//");
    // The code line before `from`, skipping comments and blank lines.
    let before = |from: usize| (0..from).rev().find(|&i| code(i)).map(|i| lines[i]);
    let mut ticks = 0;
    for (i, l) in lines.iter().enumerate() {
        if l.starts_with("p2.tick(") {
            ticks += 1;
            assert_eq!(before(i), Some(CHECK), "net.rs line {}: p2.tick without the reset check right before it", i + 1);
        }
        if l.starts_with("if !recover_chip(") {
            let after: Vec<&str> = lines[i + 1..].iter().copied().filter(|l| !l.is_empty() && !l.starts_with("//")).take(4).collect();
            assert!(after.contains(&CHECK), "net.rs line {}: recover_chip without the reset check after it: {after:?}", i + 1);
        }
        if *l == "let pass_start = crate::now();" {
            // Only the net task's busy stretch opens in between (keyed 48's P4-c).
            let mut after = lines[i + 1..].iter().copied().filter(|l| !l.is_empty() && !l.starts_with("//"));
            assert_eq!(after.next(), Some("crate::wakes::net_busy_start();"));
            assert_eq!(after.next(), Some(CHECK), "net.rs line {}: the pass does not start with the reset check", i + 1);
        }
    }
    assert_eq!(ticks, 2, "net.rs ticks P2 in two places, both checked");
    assert_eq!(net.matches("let pass_start = crate::now();").count(), 1, "the one pass start, checked above");
    assert_eq!(net.matches("CHIP_RESET.swap(").count(), 1, "the flag is taken only by chip_reset_link_down");
    assert!(net.matches("if !recover_chip(").count() >= 1);
}

/// The other half of the order (fw-m4 on 0132, after fw's 73a5ed6f): once net.rs has taken the
/// link down, the session ends in `P2::tick` before it sends anything. The first statement of
/// `P2::tick` is the session tick (it ends the session on a down link, B5.8, and on the watchdog,
/// B5.6). Every send in `tick` comes after it: the unasked record, the takeover notices, the
/// status packet, the pushes and the DDC0 pass. The board is not host-tested, so this is text.
#[test]
fn p2_tick_ends_the_session_before_its_first_send_0132() {
    let p2 = std::fs::read_to_string(firmware_root().join("board/app/src/p2.rs")).unwrap();
    let start = p2.find("    pub fn tick(&mut self, chip: &mut Chip, now: u64) {").expect("P2::tick");
    let body = &p2[start..];
    let end = body.find("\n    }\n").expect("the end of P2::tick");
    let body = &body[..end];
    let first = body.lines().skip(1).map(str::trim).find(|l| !l.is_empty() && !l.starts_with("//"));
    assert_eq!(first, Some("if let Some(e) = self.session.tick(now, self.regs.watchdog_effective(), self.link_ok) {"), "P2::tick starts with the session tick");
    let session_tick = body.find("self.session.tick(").unwrap();
    for send in ["self.unasked.tick(", "self.notices.due("] {
        let at = body.find(send).unwrap_or_else(|| panic!("{send} in P2::tick"));
        assert!(at > session_tick, "{send} before the session tick in P2::tick");
    }
    // The status packet and the pushes are P2::tick_sends', which net.rs runs only right after a
    // p2.tick of the same pass (its gated slot between), so after that pass's session tick
    // (emu's T-B10-55 run on 1c2f46b2: the tick's sends a stretch of their own between checks).
    let code = board_code("app/src/p2.rs");
    assert_eq!(
        fn_body(&code, "pubfntick_sends(&mutself,chip:&mutChip,now:u64){"),
        "{self.status_pass(chip);self.push_changed(chip,now);self.push_telemetry(chip,now);}"
    );
    let net = std::fs::read_to_string(firmware_root().join("board/app/src/net.rs")).unwrap();
    let lines: Vec<&str> = net.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with("//")).collect();
    let mut sends = 0;
    for (i, l) in lines.iter().enumerate() {
        if l.starts_with("p2.tick_sends(") {
            sends += 1;
            let tick = lines[..i].iter().rposition(|l| l.starts_with("p2.tick(")).expect("a p2.tick before p2.tick_sends");
            assert!(i - tick <= 14, "net.rs: p2.tick_sends not right after its p2.tick");
            assert!(!lines[tick..i].iter().any(|l| *l == "let pass_start = crate::now();" || l.starts_with("continue")), "in the same pass");
            assert_eq!(lines[i + 1], "step(&mut steps, 11, t);");
            assert!(lines[i + 2].contains("read_hp(&mut chip, p2, &mut rx, &mut held, &mut hp_rx, &mut steps);"), "a check after the sends");
        }
    }
    assert_eq!(sends, 2, "after each of the two ticks");
    // The DDC0 pass that sends is P2::ddc0_slot's, which net.rs runs only after a p2.tick (and so
    // after its session tick; the_ddc0_slot_runs_only_between_two_checks_of_1027_and_1029_the_first_empty).
    // The tick runs it only for the keyed pause's drain, which sends nothing (cap 0; 0142), after
    // the session tick.
    // Since proposal item 3 on emu's prove run on 3e99a61f, the drain is in P2::tick_limits, the
    // tick's DUC and limits part; it and P2::tick_key, the key path part, run only after a p2.tick
    // of the same pass, each a stretch of its own with a check after it.
    assert_eq!(body.matches("self.ddc0_pass(").count(), 0, "no DDC0 pass in the session part");
    let _ = session_tick;
    let lim = fn_body(&code, "pubfntick_limits(&mutself,chip:&mutChip,now:u64){");
    assert_eq!(lim.matches("self.ddc0_pass(").count(), 1, "the pause's drain only");
    assert!(lim.contains("ifself.ddc0.paused()||g7250_radio::ddc::keyed_pause(self.regs.stream_statusasu8){self.ddc0_pass(chip,0);}"), "the keyed pause's drain, cap 0, started from the status");
    for (part, idx) in [("p2.tick_key(", "g7250_radio::mgmt::STEP_TICK_KEY"), ("p2.tick_limits(", "g7250_radio::mgmt::STEP_TICK_LIMITS")] {
        let mut n = 0;
        for (i, l) in lines.iter().enumerate() {
            // The pass's two sites (&mut chip); read_hp_drained's safety tick (chip) is checked in
            // every_check_of_1027_also_reads_1029_one_datagram_between_checks_b10_7_0141.
            if l.starts_with(&format!("{part}&mut chip")) {
                n += 1;
                let tick = lines[..i].iter().rposition(|l| l.starts_with("p2.tick(")).expect("a p2.tick before it");
                let sends = lines[..i].iter().rposition(|l| l.starts_with("p2.tick_sends(")).expect("the tick's sends before it");
                assert!(tick < sends && i - tick <= 24, "net.rs: {part} not after its p2.tick and its sends");
                assert!(!lines[tick..i].iter().any(|l| *l == "let pass_start = crate::now();" || l.starts_with("continue")), "in the same pass");
                assert_eq!(lines[i + 1], format!("step(&mut steps, {idx}, t);"));
                assert!(lines[i + 2].contains("read_hp(&mut chip, p2, &mut rx, &mut held, &mut hp_rx, &mut steps);"), "a check after {part}");
            }
        }
        assert_eq!(n, 2, "{part} after each of the two ticks");
    }
}

/// 0132 for the status packet and the register pushes (r1.0 readiness A2): radio's
/// tests/stop_bound.rs restates how p2.rs sends them, and judges the bound through that rig. Here,
/// p2.rs keeps what the rig restates: the status packet only inside `self.session.owner()`, every
/// push only to `self.session.register_destination()` (flush_events, push_telemetry,
/// push_changed), the session end dropping the waiting batch and the push state and stopping the
/// telemetry clock, and the start starting both clocks.
#[test]
fn p2_s_status_and_push_sends_stay_as_stop_bound_s_rig_restates_them_0132() {
    let p2 = board_code("app/src/p2.rs");
    // The status packet: status_pass, from the tick's sends (P2::tick_sends), and while keyed with an owner from the net
    // task between the entries of P2_PASS (status_keyed; T-B9-01). Both keep the owner check; a
    // watchdog end or a link loss the tick finds comes at most one pass after the last such send.
    let tick_sends = fn_body(&p2, "pubfntick_sends(&mutself,chip:&mutChip,now:u64){");
    assert_eq!(tick_sends.matches("self.status_pass(chip);").count(), 1, "the tick's sends send the status packet through status_pass");
    let keyed = fn_body(&p2, "pubfnstatus_keyed(&mutself,chip:&mutChip){");
    assert_eq!(keyed, "{ifself.transmitting()&&self.status_due_us().is_some(){lett=crate::now();self.status_pass(chip);letus=crate::since(t).as_micros();self.max_status_keyed_us=self.max_status_keyed_us.max(us);crate::net::pass_part(g7250_radio::mgmt::STEP_STATUS_KEYED,us);crate::wakes::count(crate::wakes::Net::StatusKeyedUs,us);}}", "status_keyed: transmitting (from the key) with an owner only, timed (step_stkeyed_us, and status_keyed_us_ps by the second: keyed 48's P4-b)");
    // And unkeyed from every check of 1027 once due (status_check; T-B9-01's 55 ms; emu on
    // e69e873d: 71 to 77 ms gaps in an 82 ms catch-up pass).
    assert_eq!(fn_body(&p2, "pubfnstatus_check(&mutself,chip:&mutChip){"), "{if!self.transmitting()&&self.status_due_us().is_some(){self.status_pass(chip);}}");
    let net = board_code("app/src/net.rs");
    assert!(fn_body(&net, "fnread_1027(").starts_with("{letmutany=false;p2.status_check(chip);p2.status_keyed(chip);"), "at the start of every check, unkeyed and keyed (T-B9-01: no keyed check more than a period late)");
    assert_eq!(net.matches("p2.status_check(").count(), 1);
    assert_eq!(p2.matches("self.status_pass(chip);").count(), 3, "status_pass from status_check, the tick and status_keyed only");
    let pass = fn_body(&p2, "fnstatus_pass(&mutself,chip:&mutChip){");
    let owner = pass.find("ifletSome(owner)=self.session.owner(){").expect("the status packet's owner check");
    let block = block_at(pass, owner);
    assert!(block.contains("ifself.status_clock.due_us(now_us,self.transmitting(),[0,0]){"), "the status clock inside the owner check");
    // 0152 (b1) (B9.4, spec 81711261): the clock told right before it is asked whether the radio
    // transmits beside a DUC stream (keyed beside the owner's DUC I&Q, the stream running), once.
    assert!(block.contains("letbeside=self.keyed_beside_duc()&&self.duc_stream_running(now_us/1000);self.status_clock.set_beside_duc(beside);ifself.status_clock.due_us(now_us,"), "the 2 ms judgement right before the clock");
    assert_eq!(p2.matches("set_beside_duc(").count(), 1, "set at status_pass only");
    assert!(block.contains("chip.udp_send(S1025,owner.0,owner.1,&b);"), "the status packet to the owner, inside the check");
    assert_eq!(p2.matches("udp_send(S1025,").count(), 1, "one status send in p2.rs");
    let gate = "letSome(dest)=self.session.register_destination()else{return};";
    let flush = fn_body(&p2, "fnflush_events(");
    assert!(flush.starts_with(&format!("{{{gate}")), "flush_events: the destination first");
    assert!(flush.contains("self.send_regs(chip,dest,&p);"), "flush_events sends to it");
    let tlm = fn_body(&p2, "fnpush_telemetry(");
    assert!(tlm.contains("letSome(push)=self.tlm_clock.due(now,self.transmitting())else{return};"), "the fast rate from the key (0140 point 3; emu ek27)");
    assert!(tlm.find(gate).expect("push_telemetry: the destination") < tlm.find("self.send_regs(chip,dest,&pairs);").expect("push_telemetry sends to it"));
    let changed = fn_body(&p2, "fnpush_changed(");
    let none = changed.find("ifself.session.register_destination().is_none(){return;}").expect("push_changed: no destination, no push");
    assert!(none < changed.find("self.event_batch.add(&due);self.flush_events(chip,now_ms);").expect("push_changed's batch"));
    assert!(fn_body(&p2, "fnsend_regs(").contains("self.pushed.note(pairs);"), "what goes to the owner is noted");
    let events = fn_body(&p2, "fnevents_inner(");
    // From the arm's "=>{", not the pattern's own brace.
    let arm = |pat: &str| block_at(events, events.find(pat).unwrap_or_else(|| panic!("{pat}")) + pat.len() - 1);
    assert!(arm("Event::Ended{owner,reason}=>{").contains("self.pushed.session_end();self.tlm_clock.stop();self.event_batch.session_end();"), "the end drops the waiting pushes");
    let started = arm("Event::Started{owner,restart,takeover,same_host}=>{");
    assert!(started.contains("self.status_clock.start(now);") && started.contains("self.tlm_clock.start(now);"), "the start starts both clocks");
    // fw-m2's G1 on 69a9eeb0: the full set of owner sends, so that a new one cannot appear
    // unpinned. Every register packet to the owner goes through send_regs (the owner's 7250
    // counter), and it has these seven call sites, each to the session's register destination
    // read where it sends (or, for the unasked record and regport's answer, by a host-tested part
    // given that destination: unasked::part, regport::route).
    assert_eq!(p2.matches("send_counted(chip,&mutself.seq7250.owner").count(), 1, "the owner's counter only in send_regs");
    assert_eq!(p2.matches("udp_send(S7250,").count(), 2, "port 7250 only in send_counted and send_notice (the A2.4 copies to an old owner, not cut short by 0132)");
    assert_eq!(p2.matches("self.send_regs(chip,").count(), 7, "send_regs's call sites: a new one must be added here");
    for site in [
        // push_telemetry and flush_events (above).
        "letSome(dest)=self.session.register_destination()else{return};letaddrs:&[u16]=",
        "letSome(dest)=self.session.register_destination()else{return};ifletSome(p)=self.event_batch.take(now){self.send_regs(chip,dest,&p);}",
        // The session-start pairs.
        "letSome(dest)=self.session.register_destination()else{continue};letpairs=self.regs.session_start_pairs(&self.tx);self.send_regs(chip,dest,&pairs);",
        // update_stream_status.
        "ifletSome(dest)=self.session.register_destination(){self.send_regs(chip,dest,&[(regmap::addr::STREAM_STATUS,v)]);}",
        // The General packet's foreign-port LINK_STATUS push.
        "&&letSome(dest)=self.session.register_destination(){letp=[(regmap::addr::LINK_STATUS,self.regs.link_status)];self.send_regs(chip,dest,&p);}",
        // The unasked record's parts, to the destination unasked::part was given.
        "self.send_regs(chip,p.dest,&pairs);",
        // regport's answer to the owner, to the destination route takes from the session.
        "g7250_radio::regport::Dest::Owner(to)=>self.send_regs(chip,to,&ans.pairs),",
    ] {
        assert_eq!(p2.matches(site).count(), 1, "owner send site: {site}");
    }
    assert_eq!(p2.matches("self.send_record_part(chip,p)").count(), 2, "the record's parts: from tick and record_catch_up only");
    assert_eq!(p2.matches("unasked.tick(").count(), 1);
    assert_eq!(p2.matches("unasked.catch_up(").count(), 1);
    assert!(p2.contains("self.unasked.tick(self.session.register_destination(),now)") && p2.contains("self.unasked.catch_up(self.session.register_destination(),now)"), "the record given the destination in force");
    assert!(p2.contains("g7250_radio::regport::route(&self.session,"), "route reads the session's destination");
}

/// fw-m4's R1 note (coordinator, 10 Dec): the bus path does no u64 divide and switches D0-D7 with
/// one MODER read-modify-write each way. board/app/src/fpga.rs waits only the permit's cycle
/// counts (`BusPermit::waits`, worked out with the permit's constant), and `drive` and `release`
/// each change GPIOE's MODER once, through fpga_gate's masks (host-tested on all 32 bits). The
/// core clock the counts use is the board's: fpga_gate's CORE_HZ equals board/common's HSI_HZ.
#[test]
fn the_fpga_bus_waits_the_permits_cycles_and_switches_d0_d7_together() {
    let code: String = code_lines().into_iter().filter(|(p, _)| p.to_string_lossy().ends_with("board/app/src/fpga.rs")).map(|(_, c)| c).collect::<String>().split_whitespace().collect();
    for no in ["u64", "1_000_000_000", "wait_ns(", "CPU_HZ"] {
        assert!(!code.contains(no), "fpga.rs works a wait out at run time ({no})");
    }
    let body = |f: &str| {
        let at = code.find(f).unwrap_or_else(|| panic!("{f} in fpga.rs"));
        let rest = &code[at..];
        &rest[..rest[f.len()..].find("fn").map_or(rest.len(), |e| e + f.len())]
    };
    let d = body("fndrive(&self,byte:u8){");
    assert_eq!(d.matches("moder().modify(").count(), 1, "drive: one MODER write");
    assert!(d.contains("g.moder().modify(|w|w.0=moder_d0_d7_out(w.0));"), "drive: D0-D7 out together");
    let r = body("fnrelease(&self){");
    assert_eq!(r.matches("moder().modify(").count(), 1, "release: one MODER write");
    assert!(r.contains("g.moder().modify(|w|w.0=moder_d0_d7_in(w.0));"), "release: D0-D7 in together");
    let gate = std::fs::read_to_string(firmware_root().join("crates/safety/src/fpga_gate.rs")).unwrap();
    let console = std::fs::read_to_string(firmware_root().join("board/common/src/console.rs")).unwrap();
    assert!(gate.contains("pub const CORE_HZ: u32 = 64_000_000;") && console.contains("pub const HSI_HZ: u32 = 64_000_000;"), "the waits count the board's core clock");
}

/// P2-1 (gate's view on P2): each bus wait is counted at build time as a chain of dependent ALU
/// operations, not "k instructions for k cycles": `k` + 1 `adds` on one register (the +1 kept),
/// no NOP, `k` from the build's permit constant only (fpga_gate::BUILD_WAITS, which every permit of
/// the build carries, tested there). A wait above CHAIN_MAX runs the loop as before.
#[test]
fn the_fpga_bus_waits_are_chains_of_dependent_adds_from_the_builds_permit_p2_1() {
    let code = board_code("app/src/fpga.rs");
    assert!(code.contains("constW:BusWaits=BUILD_WAITS;"), "the build's permit's waits");
    assert_eq!(code.matches("BUILD_WAITS").count(), 2, "the use and W only");
    assert!(code.contains("constfnchain_len(k:u32)->u32{ifk<CHAIN_MAX{k+1}else{1}}"), "k + 1");
    assert!(code.contains("constK:u32=$k;ifK<CHAIN_MAX{unsafe{core::arch::asm!(\".rept{n}\",\"adds{r},{r},#1\",\".endr\",n=constchain_len(K),r=inout(reg)0u32=>_,options(nomem,nostack));}}else{wait_loop(K);}"), "the chain: one register, each adds on the one before");
    assert!(!code.contains("\"nop") && !code.contains("asm::nop"), "no NOP");
    assert!(code.contains("constCHAIN_MAX:u32=64;"));
    assert!(code.contains("fnwait_loop(cycles:u32){letturns=cycles.saturating_add(1);"), "the loop keeps its +1");
    assert_eq!(code.matches("wait_loop(").count(), 2, "the loop: its definition and the long-wait branch");
    let gate = std::fs::read_to_string(firmware_root().join("crates/safety/src/fpga_gate.rs")).unwrap();
    assert!(gate.contains("pub const BUILD_WAITS: BusWaits = match BUILD_PERMIT {\n    Some((_, w)) => w,\n    None => BusWaits { setup: u32::MAX, strobe: u32::MAX, turnaround: u32::MAX },\n};"), "no permit: the longest");
    assert!(gate.contains("#[cfg(feature = \"emulator-fpga-bus\")]\nconst BUILD_PERMIT: Option<(BusParams, BusWaits)> = EMULATOR_PERMIT;\n#[cfg(not(feature = \"emulator-fpga-bus\"))]\nconst BUILD_PERMIT: Option<(BusParams, BusWaits)> = CLEARED_PERMIT;"), "the permit's own sources");
}

/// Gate's view on the DSB commit: each bus wait starts after the GPIOE store before it has
/// reached GPIOE, not at the AXI-to-AHB4 bridge's early acknowledgement. So every wait in
/// board/app/src/fpga.rs follows, in program order, the store that starts its phase, then a
/// read-back from GPIOE (ODR after a BSRR store, MODER after a MODER change; neither read has a
/// side effect), then a DSB. The GPIOE accesses in Bus::read are now five a byte, not three: the
/// STB-high store, its ODR read-back, the IDR read, the STB-low store, its ODR read-back.
#[test]
fn every_fpga_bus_wait_follows_its_store_a_gpioe_read_back_and_a_dsb() {
    // P2-1: the waits are wait!(W.<phase>), counted at build time; no other wait call.
    assert!(!board_code("app/src/fpga.rs").contains("self.p.waits"), "the waits are the build's constants");
    let code = board_code("app/src/fpga.rs");
    assert!(code.contains("fnsettle_bsrr(){let_=pac::GPIOE.odr().read();cortex_m::asm::dsb();}"), "settle_bsrr: ODR read-back, then DSB");
    assert!(code.contains("fnsettle_moder(){let_=pac::GPIOE.moder().read();cortex_m::asm::dsb();}"), "settle_moder: MODER read-back, then DSB");
    // Each phase: its store, the matching read-back and DSB, its wait, nothing between.
    let phases = [
        ("g.bsrr().write(|w|w.0=bsrr_d0_d7(byte));settle_bsrr();wait!(W.turnaround);", 1),
        ("g.moder().modify(|w|w.0=moder_d0_d7_out(w.0));settle_moder();wait!(W.setup);", 1),
        ("g.moder().modify(|w|w.0=moder_d0_d7_in(w.0));settle_moder();wait!(W.turnaround);", 1),
        ("self.set(STB,p.strobe_active_high);settle_bsrr();wait!(W.strobe);", 1), // pulse
        // The read's cycle (P2-2: ReadCycle, run by fpga_gate::read_bytes in this order).
        ("fnstrobe_on(&self){pac::GPIOE.bsrr().write(|w|w.0=self.on);settle_bsrr();wait!(W.strobe);}", 1),
        ("fnlatch(&self)->u8{pac::GPIOE.idr().read().0asu8}", 1),
        ("fnstrobe_off(&self){pac::GPIOE.bsrr().write(|w|w.0=self.off);settle_bsrr();wait!(W.setup);}", 1),
    ];
    for (p, n) in phases {
        assert_eq!(code.matches(p).count(), n, "fpga.rs phase in order: {p}");
    }
    // Every wait call is one of those: six calls, each right after a settle.
    let calls: Vec<usize> = code.match_indices("wait!(").map(|(i, _)| i).collect();
    assert_eq!(calls.len(), 6, "fpga.rs's bus waits");
    for i in calls {
        let before = &code[..i];
        assert!(before.ends_with("settle_bsrr();") || before.ends_with("settle_moder();"), "a wait without a read-back and DSB before it: {}", &code[i.saturating_sub(80)..i + 30]);
    }
    assert_eq!(code.matches("settle_bsrr();").count(), 4);
    assert_eq!(code.matches("settle_moder();").count(), 2);
    let gate = std::fs::read_to_string(firmware_root().join("crates/safety/src/fpga_gate.rs")).unwrap();
    // Bus::read: five GPIOE accesses a byte (the STB-high store and its read-back, the IDR read,
    // the STB-low store and its read-back), one ReadCycle a byte through fpga_gate::read_bytes.
    let cycle = fn_body(&code, "implReadCycleforReadStrobe{");
    assert_eq!(cycle.matches(".idr()").count() + cycle.matches(".bsrr().write(").count() + cycle.matches("settle_bsrr()").count(), 5, "Bus::read: five GPIOE accesses a byte");
    // The STB words once a read, from the permit, in locals (P2-2).
    assert_eq!(fn_body(&code, "pubfnread(&self,out:&mut[u8]){"), "{letp=self.p.params;lets=ReadStrobe{on:bsrr_pin(STB,p.strobe_active_high),off:bsrr_pin(STB,!p.strobe_active_high)};g7250_safety::fpga_gate::read_bytes(&s,out);}");
    assert!(gate.contains("*s = [read_cycle(bus), read_cycle(bus), read_cycle(bus), read_cycle(bus), read_cycle(bus), read_cycle(bus)];"), "a sample's six cycles written out");
    assert!(gate.contains("fn read_cycle<B: ReadCycle>(bus: &B) -> u8 {\n    bus.strobe_on();\n    let b = bus.latch();\n    bus.strobe_off();\n    b\n}"), "a cycle: on, latch, off");
}

/// Spec b7d6d47: a ring overflow is never the key or unkey sequence's planned discard, so the
/// sequences leave no mark for the DDC0 ring: 87b176a3's mark (its function, its two main.rs
/// calls, the board trait's method and the ring's count of waiting losses) is gone and stays gone,
/// anywhere in board/ and crates/ (code only: comments and string literals are not code).
#[test]
fn the_key_and_unkey_sequences_leave_no_ring_mark_anywhere_b7d6d47() {
    for (f, code) in code_lines() {
        for name in ["hold_begins", "hold_mark", "HOLD_MARK", "lost_waiting"] {
            assert!(!code.contains(name), "{} keeps the hold mark ({name}): {code}", f.display());
        }
    }
}

/// The CH394's retry time RTIME (0x0019-0x001A) and count RCN (0x001B) stay at their reset values
/// (200 ms, 8): [HIS] HIS 40 (`8de5214c`) puts an unanswered ARP at about 1.8 to 2.0 s from them,
/// and `g7250_radio::dhcp_client::SEND_END_MS` (2.5 s) is set above that (gate review 26 N2). No
/// code names the two registers or their addresses, apart from their definitions in the driver.
#[test]
fn ch394_retry_time_and_count_stay_at_their_defaults() {
    const DEFINITIONS: [&str; 2] = ["pub const RTR: u16 = 0x0019;", "pub const RCR: u16 = 0x001B;"];
    let word = |code: &str, w: &str| {
        code.match_indices(w).any(|(i, _)| {
            let before = code[..i].chars().next_back().is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
            let after = code[i + w.len()..].chars().next().is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
            !before && !after
        })
    };
    let mut defined = 0;
    for (f, code) in code_lines() {
        let path = f.to_string_lossy();
        if path.ends_with("crates/ch394/src/lib.rs") && DEFINITIONS.contains(&code.trim()) {
            defined += 1;
            continue;
        }
        let lower = code.to_ascii_lowercase();
        for a in ["0x0019", "0x001a", "0x001b"] {
            assert!(!lower.contains(a), "{} names a CH394 retry register's address: {code}", f.display());
        }
        for w in ["RTR", "RCR"] {
            assert!(!word(&code, w), "{} names the CH394 register {w}: {code}", f.display());
        }
    }
    assert_eq!(defined, 2, "the driver defines RTR and RCR, as the scan expects");
}

/// The time driver's interrupt counts a late run by the counter's half (vendor/README.md, fourth
/// change), with the rule in the file that `g7250_safety` host-tests.
#[test]
fn vendored_embassy_keeps_late_interrupt_patch() {
    let root = firmware_root();
    let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap();
    let gp16 = read("board/vendor/embassy-stm32-0.6.0/src/time_driver/gp16.rs");
    assert!(gp16.contains("G7250 PATCH (late-interrupt)"));
    assert!(gp16.contains("#[path = \"g7250_late.rs\"]"));
    let at = gp16.find("fn on_interrupt(").unwrap();
    let body = &gp16[at..at + gp16[at..].find("\n    }\n").unwrap()];
    assert!(body.contains("g7250_late::half_periods("), "on_interrupt counts through the rule");
    assert!(!body.contains("if sr.uif()") && !body.contains("if sr.ccif(0)"), "no count per flag left");
    let late = read("board/vendor/embassy-stm32-0.6.0/src/time_driver/g7250_late.rs");
    assert!(late.contains("G7250 PATCH (late-interrupt)") && late.contains("pub fn half_periods("));
    let lib = read("crates/safety/src/lib.rs");
    let at = lib.find("#[path = \"../../../board/vendor/embassy-stm32-0.6.0/src/time_driver/g7250_late.rs\"]").expect("safety includes the rule");
    assert!(!lib[..at].trim_end().ends_with("#[cfg(test)]"), "in every build, not only the tests");
    // timekeep's begin counts pending half periods by the same rule as the interrupt.
    let timekeep = read("crates/safety/src/timekeep.rs");
    let begin = &timekeep[timekeep.find("pub fn begin(").unwrap()..timekeep.find("pub fn end(").unwrap()];
    assert!(begin.contains("crate::timekeep_late::half_periods(") && !begin.contains("over as u32 + half as u32"), "{begin}");
    assert!(read("board/vendor/README.md").contains("G7250 PATCH (late-interrupt)"));
}

/// The DWT cycle counter counts the core clock (`console::CORE_HZ`): the application's clock set-up
/// keeps the core on the HSI, undivided. A change here needs CORE_HZ and timekeep.rs changed too.
#[test]
fn core_clock_is_the_undivided_hsi() {
    let root = firmware_root().join("board");
    let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap();
    let main = read("app/src/main.rs");
    let at = main.find("fn clock_config()").unwrap();
    let body = &main[at..at + main[at..].find("\n}").unwrap()];
    for line in ["c.rcc.hsi = Some(HSIPrescaler::DIV1);", "c.rcc.pll1 = None;", "c.rcc.sys = Sysclk::HSI;", "c.rcc.d1c_pre = AHBPrescaler::DIV1;"] {
        assert_eq!(body.matches(line).count(), 1, "{line}");
    }
    for field in ["c.rcc.hsi =", "c.rcc.pll1 =", "c.rcc.sys =", "c.rcc.d1c_pre ="] {
        assert_eq!(main.matches(field).count(), 1, "set once, in clock_config: {field}");
    }
    assert!(read("common/src/console.rs").contains("pub const CORE_HZ: u32 = HSI_HZ;"));
    // Cycles are never converted with another clock.
    for f in ["common/src/flash.rs", "common/src/safe.rs", "app/src/main.rs"] {
        assert!(!read(f).contains("HSI_HZ"), "{f}");
    }
}

#[test]
fn a_measurement_build_takes_its_relays_from_0_7_s_encoded_pair_and_a_release_from_the_build_values() {
    // 0123 (a): p2.rs sets the key path's relays at every calibration change. A measurement build
    // takes them from provisional_rf (0.7's encoded P-RF-2 and P-RF-3, the set's held P-RF-2
    // first); a release from calset (the set's P-RF-2, BUILD_P_RF_3). Each call under its cfg,
    // and no other set_relays in the board.
    let src = std::fs::read_to_string(firmware_root().join("board/app/src/p2.rs")).unwrap();
    let release = "#[cfg(not(feature = \"measurement\"))]\n        self.key.set_relays(g7250_radio::calset::relays_of_set(set));";
    let measurement = "#[cfg(feature = \"measurement\")]\n        self.key.set_relays(g7250_radio::provisional_rf::relays_of_set(set));";
    assert!(src.contains(release), "the release route under not(measurement)");
    assert!(src.contains(measurement), "the measurement route under measurement");
    assert_eq!(src.matches("set_relays(").count(), 2, "no other relay source in p2.rs");
    for e in std::fs::read_dir(firmware_root().join("board/app/src")).unwrap() {
        let f = e.unwrap().path();
        if f.file_name().is_some_and(|n| n != "p2.rs") && f.extension().is_some_and(|x| x == "rs") {
            assert!(!std::fs::read_to_string(&f).unwrap().contains("set_relays("), "{} sets no relays", f.display());
        }
    }
}

/// B10.7 "DDC0 beside a DUC stream" item 2 armed and unkeyed (spec 7a312051; fix (4)): DDC0 has
/// the bus first whatever the arm, and 1029's budget (none while a DDC0 packet waits, else one
/// datagram a check) does not test the arm state either; only the read's length does (from the
/// arm on in full, P2::duc_header_only). radio's armed_unkeyed_pass test models the rule.
#[test]
fn ddc0_first_and_the_1029_budget_do_not_test_the_arm_b10_7_item_2() {
    let p2 = board_code("app/src/p2.rs");
    assert_eq!(fn_body(&p2, "pubfnddc0_first(&self)->bool{"), "{self.regs.stream_status asu8==g7250_radio::stream::RUNNING&&!self.keyed_beside_duc()}".replace(' ', ""));
    assert_eq!(fn_body(&p2, "pubfnkeyed_beside_duc(&self)->bool{"), "{self.transmitting()&&self.key.duc_iq_in_use_from_the_sequence()}");
    let net = board_code("app/src/net.rs");
    let drained = fn_body(&net, "fnread_hp_drained(");
    let budget = drained.find("letduc_max=if!first{").expect("the 1029 budget");
    let end = drained[budget..].find("};").expect("its end") + budget;
    let rule = &drained[budget..end];
    assert!(rule.contains("}elseifp2.ddc0_backlog(){"), "none while a DDC0 packet waits");
    for arm in ["ArmState", "tx.state()", "armed", "duc_header_only"] {
        assert!(!rule.contains(arm), "the budget does not test {arm}");
        assert!(!fn_body(&p2, "pubfnddc0_first(&self)->bool{").contains(arm));
    }
}

/// Gate 303 (T-A3-76, tb 82797dde; spec 3f96443e: SEND is PC7, PF6 and PH11 until P-SYS-8): at
/// the unkey's T/R step the three T/R lines go back to their RX levels by plain GPIO writes
/// (safe::KeySequence.unkey_step over keyseq's ALL_BACK) before chain A's frame (bit 7 clear) is
/// shifted and latched, so chain A is written strictly after the lines' return.
#[test]
fn at_the_unkey_chain_a_is_written_after_the_three_t_r_lines_are_back_gate_303() {
    let main = board_code("app/src/main.rs");
    let step = fn_body(&main, "fnunkey_step(&mutself,s:g7250_safety::keyseq::UnkeyStep){");
    let pins = step.find("safe::KeySequence.unkey_step(s);").expect("the pins back");
    let shift = step.find("spi1::shift_then(frame,safe::chain_a_latch_pulse)").expect("chain A's frame");
    assert!(pins < shift, "the pins first, then chain A");
    assert_eq!(step.matches("spi1::").count(), 1, "one chain A write in the unkey step");
    let ks = code_of(&std::fs::read_to_string(firmware_root().join("crates/safety/src/keyseq.rs")).unwrap());
    let back = ks.find("constALL_BACK:[(Port,u8);9]=[").expect("ALL_BACK");
    let list = &ks[back..back + ks[back..].find("];").unwrap()];
    assert_eq!(list.matches("TR_AND_RX_ATTENUATOR[").count(), 7, "the whole T/R step back, its T/R lines among them");
    // T-A3-75, T-A3-76 (emu on 660a2a4e): chain A's output enable PA10 is the list's last pin, a
    // later write than every T/R line's (keyseq tests pin the writes' order).
    assert!(list.ends_with("TR_AND_RX_ATTENUATOR[6],BIAS_AND_CHAIN_A[1],"), "{list}");
    assert!(ks.contains("constBIAS_AND_CHAIN_A:[(Port,u8);2]=[safe_state::PA_DAC_RESET,safe_state::CHAIN_A_OE];"));
    assert!(ks.contains("constTR_AND_RX_ATTENUATOR:[(Port,u8);7]=[safe_state::TR_LINES[0],safe_state::TR_LINES[1],safe_state::TR_LINES[2],safe_state::TR_LINES[3],"), "every T/R line in the T/R step");
    let ss = code_of(&std::fs::read_to_string(firmware_root().join("crates/safety/src/safe_state.rs")).unwrap());
    assert!(ss.contains("pubconstTR_LINES:[(Port,u8);4]=[(F,4),(F,6),(C,7),(H,11)];"), "PF6, PC7 and PH11 among the T/R lines");
}

/// Gate's N1 on 2927adea (287): the keyer timer's sync pends TIM7 and then reads the mirror,
/// which holds only while sync runs below TIM7's priority (TIM7 then preempts at the pend). sync
/// runs from BoardRf::cw_sync, BoardRf is made only in p2.rs, P2 lives in the net task, and the net
/// task runs on the thread-mode executor; no interrupt handler and no task of the safety executor
/// reaches P2, BoardRf or the keyer's sync.
#[test]
fn the_keyer_timer_s_sync_runs_only_in_thread_mode_below_tim7_n1_287() {
    let main = board_code("app/src/main.rs");
    assert_eq!(fn_body(&main, "fncw_sync(&mutself,cw:&mutg7250_safety::cw::CwKeyer,i:&g7250_safety::keypath::CwInputs<'_>){"),
        "{cw_timer::sync(cw,i.active,i.dot,i.dash,i.duc,i.duc_generation);}");
    // sync's one caller, and BoardRf made only in p2.rs.
    for e in std::fs::read_dir(firmware_root().join("board/app/src")).unwrap() {
        let f = e.unwrap().path();
        if f.extension().is_none_or(|x| x != "rs") {
            continue;
        }
        let name = f.file_name().unwrap().to_str().unwrap().to_string();
        let code = board_code(&format!("app/src/{name}"));
        let syncs = code.matches("cw_timer::sync(").count();
        assert_eq!(syncs, usize::from(name == "main.rs"), "{name}: cw_timer::sync only from BoardRf::cw_sync");
        if name != "p2.rs" {
            assert!(!code.contains("crate::BoardRf;") && !code.contains("=BoardRf;"), "{name}: no BoardRf outside p2.rs");
        }
    }
    let p2 = board_code("app/src/p2.rs");
    assert!(p2.matches("crate::BoardRf;").count() >= 1);
    // The net task, which holds P2, on the thread-mode spawner; the safety executor runs tx_path only.
    assert_eq!(main.matches("spawner.spawn(net::run(").count(), 1, "the net task in thread mode");
    assert!(!main.contains("safety.spawn(net::run("));
    assert_eq!(main.matches("safety.spawn(").count(), 1, "the safety executor runs one task");
    assert!(main.contains("safety.spawn(tx_path().unwrap());"));
    let tx_path = fn_body(&main, "asyncfntx_path(){");
    for name in ["P2", "p2", "BoardRf", "cw_sync", "cw_timer::sync", "net::"] {
        assert!(!tx_path.contains(name), "tx_path does not reach {name}");
    }
    // The interrupt handlers: each one call, none of them the key path.
    assert_eq!(fn_body(&main, "fnTIM6_DAC(){"), "{backstop::on_tick();}");
    assert_eq!(fn_body(&main, "fnTIM7(){"), "{cw_timer::on_tick();}");
    assert_eq!(fn_body(&main, "unsafefnCEC(){"), "{unsafe{SAFETY_EXECUTOR.on_interrupt()}}");
    // And the priorities: TIM7 (2) above the safety executor (6), thread mode below both; the
    // board checks the layout at every roll (irq_priorities_check).
    let bs = code_of(&std::fs::read_to_string(firmware_root().join("crates/safety/src/backstop.rs")).unwrap());
    assert!(bs.contains("letp=iftim6{0}elseiftim7{2}elseifcec{6}"), "TIM6 0, TIM7 2, CEC 6: TIM7 preempts the safety executor");
}

#[test]
fn a_measurement_build_reads_non_zero_in_discovery_byte_23_whatever_fw_beta() {
    // 0105 addendum (spec 9742786a): a measurement build is shown by discovery byte 23 non-zero
    // and by its start lines (provisional_rf::start_lines). Byte 23 is Identity::beta
    // (proto discovery.rs), set once, in main.rs: a release with FW_BETA false must still give a
    // measurement build a non-zero byte 23.
    let src = std::fs::read_to_string(firmware_root().join("board/app/src/main.rs")).unwrap();
    // The emulator keying build too (0129 (a) item 2: a host shows which build runs).
    assert!(src.contains("beta: FW_BETA || cfg!(feature = \"measurement\") || cfg!(feature = \"emu-keys\") || cfg!(feature = \"emu-ddc0\"),"), "byte 23 from FW_BETA, the measurement feature or an emulator build (emu-keys, emu-ddc0)");
    assert_eq!(src.matches("discovery::Identity {").count(), 1, "one discovery identity");
    for e in std::fs::read_dir(firmware_root().join("board/app/src")).unwrap() {
        let f = e.unwrap().path();
        if f.file_name().is_some_and(|n| n != "main.rs") && f.extension().is_some_and(|x| x == "rs") {
            assert!(!std::fs::read_to_string(&f).unwrap().contains("discovery::Identity {"), "{} makes no discovery identity", f.display());
        }
    }
}

#[test]
fn no_wideband_packet_is_sent_while_wideband_is_not_offered_b6_10_b() {
    // B6.10 (before M2): no wideband packets are sent. Port 1027 sends only wideband data
    // (Table B2-1), so while p2.rs's WB_OFFERED is false no board file may send on its socket
    // or use the wideband framer (radio::wideband, built and tested on the host, 3ebc3f6).
    let p2 = std::fs::read_to_string(firmware_root().join("board/app/src/p2.rs")).unwrap();
    if !p2.contains("const WB_OFFERED: bool = false;") {
        return; // offered: this guard no longer applies (M2)
    }
    for e in std::fs::read_dir(firmware_root().join("board/app/src")).unwrap() {
        let f = e.unwrap().path();
        if f.extension().is_some_and(|x| x == "rs") {
            let src: String = std::fs::read_to_string(&f).unwrap().split_whitespace().collect();
            for bad in ["udp_send(S1027", "udp_send(crate::p2::S1027", "udp_send(p2::S1027", "wideband::Wideband", "wideband::frame"] {
                assert!(!src.contains(bad), "{} has {bad} while WB_OFFERED is false", f.display());
            }
        }
    }
}

#[test]
fn only_main_rs_calls_the_pa_dac_and_only_for_the_drive_channel() {
    let mut bias_words = 0;
    // fw-m2's review of the TX path, F1: the PA DAC's driver writes DAC channel 1, the drive, and
    // nothing else (a bias write must record safe::DAC_BIAS_LAST, which the TX path check reads).
    // pa_dac:: is named only in main.rs, by its install line, by write_drive and by
    // write_bias_zero (A3.9a item 1c, 0131: code 0 to the bias channels only, called once, in
    // BoardSequence::bias_safe after PB14 low, which records the 0s in safe::DAC_BIAS_LAST);
    // pa_dac.rs has no public function that takes a channel or a bias code, and builds its words
    // for DRIVE_CHANNEL or, with code 0, for keyseq::FACTS.bias_channels.
    let calls = ["pa_dac::install(", "pa_dac::write_drive(", "pa_dac::write_bias_zero()", "pa_dac::write_bias(bias)"];
    for (f, code) in code_lines() {
        let path = f.to_string_lossy();
        for (i, _) in code.match_indices("pa_dac::") {
            assert!(path.ends_with("board/app/src/main.rs"), "{} names pa_dac: {code}", f.display());
            assert!(calls.iter().any(|c| code[i..].starts_with(c)), "main.rs calls pa_dac other than install and write_drive: {code}");
        }
        if path.ends_with("board/app/src/pa_dac.rs") {
            assert!(!code.contains("channel:"), "pa_dac.rs takes a channel: {code}");
            for (i, _) in code.match_indices("pa_dac_word(") {
                let rest = &code[i + 12..];
                assert!(rest.starts_with("g7250_safety::keyseq::DRIVE_CHANNEL,") || rest.starts_with("ch, 0)") || rest.starts_with("ch, code)"), "pa_dac.rs writes a channel other than the drive or a bias channel: {code}");
            }
            if code.contains("pa_dac_word(ch, 0)") {
                bias_words += 1;
            }
        }
    }
    assert_eq!(bias_words, 1, "one bias 0 word");
    // The transmit bias (S2-6; coordinator, 10 Dec): the permit's codes to FACTS.bias_channels
    // only, called once, at BiasAndChainA after PB14 high, recorded in DAC_BIAS_LAST before the
    // result is looked at.
    let pa_c: String = std::fs::read_to_string(firmware_root().join("board/app/src/pa_dac.rs")).unwrap().split_whitespace().collect();
    assert!(pa_c.contains("for(ch,code)ing7250_safety::keyseq::FACTS.bias_channels.into_iter().zip(codes){ok&=g7250_safety::keyseq::pa_dac_word(ch,code).is_some_and(write_word);}"), "the bias words: the codes to FACTS.bias_channels, nothing else");
    assert_eq!(pa_c.matches("pa_dac_word(ch,code)").count(), 1);
    let main_k: String = code_lines().into_iter().filter(|(p, _)| p.to_string_lossy().ends_with("board/app/src/main.rs")).map(|(_, c)| c).collect::<String>().split_whitespace().collect();
    assert_eq!(main_k.matches("pa_dac::write_bias(").count(), 1, "write_bias has one caller");
    assert!(main_k.contains("safe::KeySequence.key_step(s);letbias=cortex_m::interrupt::free(|cs|KEY_BIAS.borrow(cs).get());for(b,c)insafe::DAC_BIAS_LAST.iter().zip(bias){b.store(c,core::sync::atomic::Ordering::Relaxed);}if!pa_dac::write_bias(bias){returnfalse;}"), "after PB14 high, recorded first");
    assert!(main_k.contains("cortex_m::interrupt::free(|cs|KEY_BIAS.borrow(cs).set(permit.bias()));"), "the codes are this key's permit's");
    let pa: String = std::fs::read_to_string(firmware_root().join("board/app/src/pa_dac.rs")).unwrap().split_whitespace().collect();
    assert!(pa.contains("forching7250_safety::keyseq::FACTS.bias_channels{ok&=g7250_safety::keyseq::pa_dac_word(ch,0).is_some_and(write_word);}"), "the bias words are code 0 to FACTS.bias_channels, nothing else");
    let main_c: String = code_lines().into_iter().filter(|(p, _)| p.to_string_lossy().ends_with("board/app/src/main.rs")).map(|(_, c)| c).collect::<String>().split_whitespace().collect();
    // Three callers, each writing 0 behind PB14 low or before PB14 is released: A3.9a item 1c's
    // bias_safe; the key's BiasAndChainA before PB14 high (the shift register then holds a 0 for
    // the first LD, HIS 85); the unkey's TrBiasChainABack after a key reached its bias step.
    assert_eq!(main_c.matches("pa_dac::write_bias_zero()").count(), 3, "write_bias_zero has three callers");
    assert!(main_c.contains("KeyStep::BiasAndChainA=>{if!pa_dac::write_bias_zero(){returnfalse;}KEYED_BUSES.store(true,core::sync::atomic::Ordering::Relaxed);safe::KeySequence.key_step(s);"), "the key writes the 0s before PB14 is released");
    assert!(main_c.contains("ifs==UnkeyStep::TrBiasChainABack&&KEYED_BUSES.swap(false,core::sync::atomic::Ordering::Relaxed){if!pa_dac::write_bias_zero(){bias_zero_failed();}forbin&safe::DAC_BIAS_LAST{b.store(0,core::sync::atomic::Ordering::Relaxed);}"), "the unkey writes the 0s after its pins (PB14 low), recorded");
    assert!(main_c.contains("fnbias_safe(&mutself){#[cfg(feature=)]emu_keys::note_step(g7250_safety::emu_keys::Step::BiasSafe);safe::KeySequence.bias_safe();if!pa_dac::write_bias_zero(){bias_zero_failed();}forbin&safe::DAC_BIAS_LAST{b.store(0,core::sync::atomic::Ordering::Relaxed);}}"), "PB14 low first, then the bias 0 writes, recorded in DAC_BIAS_LAST");
    let main_rs = std::fs::read_to_string(firmware_root().join("board/app/src/main.rs")).unwrap();
    assert!(main_rs.contains("pa_dac::write_drive("), "the scan sees main.rs's drive writes");
    let pa_dac = std::fs::read_to_string(firmware_root().join("board/app/src/pa_dac.rs")).unwrap();
    assert!(pa_dac.contains("pa_dac_word(g7250_safety::keyseq::DRIVE_CHANNEL,"), "the scan sees pa_dac.rs's word");
}

#[test]
fn chain_a_s_latch_pulse_follows_only_its_own_frame_on_spi1() {
    // fw-m2's review of the TX path, F4: SCK and MOSI are shared by chain A, chain B and the ATU
    // latches, so a PA11 pulse outside spi1::shift_then latches whatever byte last crossed SPI1.
    // safe::chain_a_latch_pulse is named only in safe.rs (its definition) and in main.rs, and
    // there only as the latch argument of spi1::shift_then; spi1::shift_then is named only in
    // main.rs and rf_path.rs.
    const PULSE: &str = "chain_a_latch_pulse";
    let mut seen = false;
    for (f, code) in code_lines() {
        let path = f.to_string_lossy();
        if code.contains(PULSE) && !path.ends_with("board/common/src/safe.rs") {
            assert!(path.ends_with("board/app/src/main.rs"), "{} names {PULSE}: {code}", f.display());
            for (i, _) in code.match_indices(PULSE) {
                let before = code[..i].trim_end();
                assert!(before.ends_with("safe::") && code[..i].contains("spi1::shift_then("), "main.rs names {PULSE} outside spi1::shift_then's latch argument: {code}");
                assert!(code[i + PULSE.len()..].trim_start().starts_with(')'), "main.rs calls {PULSE} itself: {code}");
            }
            seen = true;
        }
        if code.contains("shift_then(") && !path.ends_with("board/app/src/spi1.rs") {
            assert!(path.ends_with("board/app/src/main.rs") || path.ends_with("board/app/src/rf_path.rs"), "{} calls spi1::shift_then: {code}", f.display());
        }
    }
    assert!(seen, "the scan sees main.rs's relay write");
}

#[test]
fn the_pa_dac_and_spi1_guards_see_no_renamed_import_and_no_raw_spi2_write() {
    // fw-m2's check of a88701a and 16b5b81: the two guards above read text, so a renamed import
    // (use crate::pa_dac as x; use crate::spi1::shift_then as s) or a glob import would reach the
    // drivers under a name they do not look for, and a raw SPI2 register write or a second word
    // inside pa_dac.rs would pass them. Refused here: `as` after any of these names, anywhere;
    // outside their own modules, write_drive and shift_then only as pa_dac::write_drive( and
    // spi1::shift_then(; in pa_dac.rs, SPI2's registers only read (the TXC wait), one transfer,
    // and that transfer only of the one word pa_dac_word builds for the drive channel.
    const NAMES: &[&str] = &["pa_dac", "spi1", "write_drive", "write_bias_zero", "write_bias", "write_word", "shift_then", "chain_a_latch_pulse"];
    const RAW: &[&str] = &["unsafe", "write_volatile", "ptr::", ".modify(", ".write(", "txdr", "blocking_transfer", "blocking_read", "as_ptr", "write_value"];
    let is_ident = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let (mut writes, mut words, mut word_built) = (0, 0, 0);
    let (mut drive_calls, mut shift_calls) = (0, 0);
    for (f, code) in code_lines() {
        let path = f.to_string_lossy();
        let spaced: String = code.split_whitespace().collect::<Vec<_>>().join(" ");
        let compact: String = code.split_whitespace().collect();
        for n in NAMES {
            for (i, _) in spaced.match_indices(n) {
                assert!(!spaced[i + n.len()..].starts_with(" as "), "{} renames {n}: {code}", f.display());
            }
        }
        if !path.ends_with("board/app/src/pa_dac.rs") {
            for (i, _) in compact.match_indices("write_drive") {
                assert!(compact[..i].ends_with("pa_dac::") && compact[i + 11..].starts_with('('), "{} names write_drive other than as pa_dac::write_drive(: {code}", f.display());
                drive_calls += 1;
            }
        }
        if !path.ends_with("board/app/src/pa_dac.rs") {
            assert!(!compact.contains("write_word"), "{} names pa_dac's write_word: {code}", f.display());
        }
        if !path.ends_with("board/app/src/spi1.rs") {
            for (i, _) in compact.match_indices("shift_then") {
                assert!(compact[..i].ends_with("spi1::") && compact[i + 10..].starts_with('('), "{} names shift_then other than as spi1::shift_then(: {code}", f.display());
                shift_calls += 1;
            }
        }
        if path.ends_with("board/app/src/pa_dac.rs") {
            for (i, _) in compact.match_indices("pac::SPI2") {
                assert!(compact[i + 9..].starts_with(".sr().read()"), "pa_dac.rs does more than read SPI2's status: {code}");
            }
            for r in RAW {
                assert!(!compact.contains(r), "pa_dac.rs has {r}: {code}");
            }
            for (i, _) in compact.match_indices("blocking_write(") {
                assert!(compact[i + 15..].starts_with("&word)"), "pa_dac.rs writes other than its word: {code}");
                writes += 1;
            }
            if compact.contains("letSome(word)=g7250_safety::keyseq::pa_dac_word(g7250_safety::keyseq::DRIVE_CHANNEL,") {
                word_built += 1;
            }
            for (i, _) in compact.match_indices("word") {
                let before = compact[..i].chars().next_back().is_some_and(is_ident);
                let after = compact[i + 4..].chars().next().is_some_and(is_ident);
                if !before && !after {
                    words += 1;
                }
            }
        }
    }
    assert_eq!(writes, 1, "pa_dac.rs makes exactly one SPI2 transfer");
    assert_eq!(word_built, 1, "pa_dac.rs builds its word once, from pa_dac_word for the drive channel");
    // The drive word: built (let Some(word)) and handed on (write_word(word)); write_word's
    // parameter (word:) and its one transfer (&word): nothing else (no second binding, no change).
    assert_eq!(words, 4, "pa_dac.rs's word is built, handed to write_word and sent, nothing else");
    assert!(drive_calls >= 1 && shift_calls >= 1, "the scan sees main.rs's drive writes and the SPI1 calls");
}

#[test]
fn one_builder_of_the_0x01_frame_and_only_rx_rs_writes_it_i2() {
    // fw-m2's integration check, I2: the 0x01 configuration frame has one builder,
    // rx_frame::ConfigFrame (the receive frame and the transmit bits over it). config_frame is
    // crate-private and called only in rx_frame.rs; Command::Config, the command that writes a
    // 0x01 frame, is named only in fpga_gate.rs (its definition) and in rx.rs, whose frame comes
    // from the builder (rx::CONFIG).
    let mut config_writes = 0;
    for (f, code) in code_lines() {
        let path = f.to_string_lossy();
        if code.contains("config_frame(") {
            assert!(path.ends_with("crates/safety/src/rx_frame.rs"), "{} builds a 0x01 frame outside the builder: {code}", f.display());
        }
        if code.contains("Command::Config") && !path.ends_with("crates/safety/src/fpga_gate.rs") {
            assert!(path.ends_with("board/app/src/rx.rs"), "{} writes a 0x01 frame: {code}", f.display());
            config_writes += 1;
        }
    }
    assert_eq!(config_writes, 1, "one 0x01 write, rx.rs's");
    let rx: String = std::fs::read_to_string(firmware_root().join("board/app/src/rx.rs")).unwrap().split_whitespace().collect();
    assert!(rx.contains("CONFIG.lock(|c|{letmutb=c.get();letSome(f)=b.receive(self.permit,self.cal,w.ksps,w.word)else{returnfalse};letok=write_config(self.permit,&f);ifok{b.off_written();c.set(b);}ok})"), "rx.rs's frame comes from the builder, which takes it only once written (K2); on the bus while RF off is owed it is the RF off (F1)");
    // I2's second rule: a key step's 0x01 write goes through the builder too, with the DDC0
    // reader paused around it (keyseq::write_key_frame, host-tested), and needs the bus permit.
    assert!(rx.contains("pubfnkey_frame(tx_on:bool)->bool{letSome(permit)=g7250_safety::fpga_gate::permit()else{returnfalse};"), "key_frame needs the permit");
    assert!(rx.contains("letok=g7250_safety::keyseq::write_key_frame(&mutKeyBus{permit:&permit},frame);ifok{b.off_written();}ifok||!tx_on{c.set(b);}ok})"), "key_frame writes with the reader paused; a key's change is taken only once written (K2), RF off's owed state always, so no later frame carries the bits again (F1)");
    assert_eq!(rx.matches("write_config(").count(), 3, "one definition, the receive write and the key step's write");
    let frame: String = std::fs::read_to_string(firmware_root().join("crates/safety/src/rx_frame.rs")).unwrap().split_whitespace().collect();
    assert!(frame.contains("pub(crate)fnconfig_frame("), "config_frame stays crate-private");
}

#[test]
fn a_failed_drive_write_enters_the_fault_never_a_bare_reassert_t_a3_79() {
    // spec 5fdd109 (T-A3-79; fw-m2's review of the TX path, F2): a drive DAC write that fails
    // while keying is INTERNAL_ERROR through the fault entry (A3.5), not safe::reassert outside the
    // unkey sequence. In main.rs every pa_dac::write_drive failure while keying calls
    // drive_failed, which marks the code not written and raises INTERNAL_ERROR named "pa_dac".
    let main_rs: String = code_lines().into_iter().filter(|(p, _)| p.to_string_lossy().ends_with("board/app/src/main.rs")).map(|(_, c)| c).collect::<String>().split_whitespace().collect();
    assert!(main_rs.contains("fndrive_failed(){drive_writer(|w|w.failed());fault::raise_internal(g7250_safety::fault::internal::PA_DAC);}"), "drive_failed marks the code and raises INTERNAL_ERROR");
    assert!(main_rs.contains("if!pa_dac::write_drive(code){drive_failed();returnfalse;}"), "the RF step's write failure enters the fault");
    assert!(main_rs.contains("&&!pa_dac::write_drive(code){drive_failed();}"), "a keyed drive change's failure enters the fault");
    let at = main_rs.find("fndrive_level(&mutself,level:u8){").expect("BoardRf::drive_level");
    let rest = &main_rs[at + 2..];
    let body = &rest[..rest.find("fn").unwrap_or(rest.len())];
    assert!(!body.contains("reassert"), "drive_level never reasserts by itself: {body}");
    // What the image detects as a failed write (the fixture's question for T-A3-79): the driver's
    // write returning an error (an SPI2 status error flag: MODF, TIFRE or CRCE, in the vendored
    // driver's check_error_flags), or TXC still clear after the bounded wait; no read-back. These
    // are write_drive's only false returns after the word is built, in this order.
    let pa: String = code_lines().into_iter().filter(|(p, _)| p.to_string_lossy().ends_with("board/app/src/pa_dac.rs")).map(|(_, c)| c).collect::<String>().split_whitespace().collect();
    let write = pa.find("ifd.spi.blocking_write(&word).is_err(){returnfalse;}").expect("the driver's error is a failure");
    let txc = pa.find("if!g7250_safety::keyseq::bounded_wait(||crate::now()>end,||embassy_stm32::pac::SPI2.sr().read().txc()){returnfalse;}").expect("TXC past the bound is a failure");
    assert!(write < txc);
    // The third: the backstop's mark at LD (0147 (b)), a refusal after A3.6 "Stall while keyed"
    // acted, which resets at once; not a write failure the image detects.
    assert_eq!(pa[write..].matches("returnfalse").count(), 3, "no other failure after the write: no read-back");
    assert_eq!(pa[txc..].matches("ifcrate::backstop::stalled(){returnfalse;}").count(), 1);
    let driver = std::fs::read_to_string(firmware_root().join("board/vendor/embassy-stm32-0.6.0/src/spi/mod.rs")).unwrap();
    for flag in ["sr.modf()", "sr.tifre()", "sr.crce()"] {
        assert!(driver.contains(flag), "the vendored driver still checks {flag}");
    }
}

#[test]
fn chain_a_s_latch_pulse_drives_pa11_alone_so_a_reassert_before_it_holds() {
    // fw-m2's integration check, I1, and safe_state's
    // a_reassert_between_a_chain_a_byte_and_its_latch_leaves_chain_a_s_outputs_disabled_i1: a
    // reassert between a byte and its latch drives PA10 high; the pulse after it must not enable
    // chain A again. Its body drives CHAIN_A_LATCH and nothing else, and names no output enable.
    let safe = std::fs::read_to_string(firmware_root().join("board/common/src/safe.rs")).unwrap();
    let start = safe.find("pub fn chain_a_latch_pulse() {").expect("safe.rs defines chain_a_latch_pulse");
    let body = &safe[start..start + safe[start..].find("\n}\n").expect("its body ends")];
    let code: Vec<&str> = body.lines().map(|l| l.split("//").next().unwrap()).collect();
    let drives: Vec<&&str> = code.iter().filter(|l| l.contains("drive(")).collect();
    assert_eq!(drives.len(), 2, "one low, one high: {body}");
    for l in drives {
        assert!(l.trim_start().starts_with("drive(CHAIN_A_LATCH.0, CHAIN_A_LATCH.1,"), "the pulse drives a pin other than PA11: {l}");
    }
    for bad in ["OE", "reassert", "pins_out", "input_pull_up", "GPIO"] {
        assert!(!code.iter().any(|l| l.contains(bad)), "the pulse names {bad}: {body}");
    }
}

#[test]
fn no_critical_section_holds_off_drdy_for_an_spi_transfer() {
    // fw-m2's integration check, I1 (B11.7): a byte on SPI1 (about 9 us at 1 MHz) or a word on
    // SPI2 inside cortex_m::interrupt::free masks the DRDY interrupt (18.9 us period), and a
    // second DRDY folds into the pending bit and is lost. spi1.rs and pa_dac.rs lock with a
    // thread-mode mutex (no interrupt masking) and refuse a call with interrupts masked
    // (crate::interrupts_masked, PRIMASK and BASEPRI); no critical section anywhere in the board
    // crates wraps a spi1::shift_then or pa_dac::write_drive call.
    const MASKS: &[&str] = &["free(", "critical_section::with(", "interrupt::Mutex", "CriticalSection"];
    let mut by_file: Vec<(PathBuf, Vec<String>)> = Vec::new();
    for (f, code) in code_lines() {
        match by_file.last_mut() {
            Some((p, v)) if *p == f => v.push(code),
            _ => by_file.push((f, vec![code])),
        }
    }
    let mut drivers = 0;
    for (f, lines) in &by_file {
        let path = f.to_string_lossy();
        if path.ends_with("board/app/src/spi1.rs") || path.ends_with("board/app/src/pa_dac.rs") {
            drivers += 1;
            let mut all: String = lines.concat().split_whitespace().collect();
            // The one exception (0147 (b), gate's N2 on 226): pa_dac.rs reads the backstop's mark
            // and pulses LD in one short critical section, after the transfer has ended (TXC), so
            // no SPI transfer is inside it; taken out before the scan.
            if path.ends_with("board/app/src/pa_dac.rs") {
                let ld = "letlatched=cortex_m::interrupt::free(|_|{ifcrate::backstop::stalled(){returnfalse;}d.ld.set_high();cortex_m::asm::delay(LD_CYCLES);d.ld.set_low();true});";
                assert_eq!(all.matches(ld).count(), 1, "the LD section, as it is");
                all = all.replace(ld, "");
            }
            for m in MASKS {
                assert!(!all.contains(m), "{} masks interrupts ({m})", f.display());
            }
            assert!(all.contains("Mutex<ThreadModeRawMutex,RefCell<State>>"), "{} locks other than with a thread-mode mutex", f.display());
            let refused = all.matches("ifcrate::interrupts_masked(){returnfalse;}").count();
            assert_eq!(refused, 1, "{} refuses a transfer with interrupts masked, once, at its entry", f.display());
            let lock = all.find(".lock(|s|{").expect("the transfer runs under the lock");
            assert!(all.find("ifcrate::interrupts_masked()").unwrap() < lock, "{} checks the mask before it locks", f.display());
        }
        if path.contains("/board/") {
            // A critical section's braces, line by line: no transfer call inside one.
            let mut depth: i64 = 0;
            let mut inside = false;
            for code in lines {
                if !inside && (code.contains("free(") || code.contains("critical_section::with(") || code.contains("pin_config(")) {
                    inside = true;
                    depth = 0;
                }
                if inside {
                    assert!(!code.contains("shift_then(") && !code.contains("write_drive("), "{} calls an SPI transfer inside a critical section: {code}", f.display());
                    depth += code.matches(['{', '(']).count() as i64 - code.matches(['}', ')']).count() as i64;
                    if depth <= 0 {
                        inside = false;
                    }
                }
            }
        }
    }
    assert_eq!(drivers, 2, "the scan sees spi1.rs and pa_dac.rs");
    let main_rs: String = std::fs::read_to_string(firmware_root().join("board/app/src/main.rs")).unwrap().split_whitespace().collect();
    assert!(
        main_rs.contains("cortex_m::register::primask::read().is_inactive()||cortex_m::register::basepri::read()!=0"),
        "crate::interrupts_masked reads PRIMASK and BASEPRI"
    );
    // fw-m2's review of 4a88615: N1, a call from a handler is refused (the thread-mode lock would
    // panic there); R1, an SPI bring-up's pin configuration runs in crate::pin_config, which is a
    // critical section around its closure and nothing else, and safe::drive and
    // safe::input_pull_up do their configuration read-modify-writes in one.
    assert!(main_rs.contains("||cortex_m::peripheral::SCB::vect_active()!=cortex_m::peripheral::scb::VectActive::ThreadMode"), "interrupts_masked refuses handler mode");
    assert!(main_rs.contains("pub(crate)fnpin_config<R>(f:implFnOnce()->R)->R{cortex_m::interrupt::free(|_|f())}"), "pin_config is a critical section around its closure only");
    for f in ["board/app/src/spi1.rs", "board/app/src/pa_dac.rs"] {
        let code: String = code_lines().into_iter().filter(|(p, _)| p.to_string_lossy().ends_with(f)).map(|(_, c)| c).collect::<String>().split_whitespace().collect();
        assert_eq!(code.matches("crate::pin_config(||").count(), 1, "{f} brings its pins up in pin_config, once");
    }
    let safe: String = code_lines().into_iter().filter(|(p, _)| p.to_string_lossy().ends_with("board/common/src/safe.rs")).map(|(_, c)| c).collect::<String>().split_whitespace().collect();
    for f in ["fndrive(port:Port,pin:u8,high:bool){", "pub(crate)fninput_pull_up(port:Port,pin:u8){"] {
        let at = safe.find(f).expect("safe.rs defines it");
        let rest = &safe[at + f.len()..];
        let body = &rest[..rest.find("fn").expect("a function follows")];
        let cs = body.find("cortex_m::interrupt::free(|_|{").expect("its configuration in a critical section");
        assert!(!body[..cs].contains(".modify("), "{f}: every read-modify-write inside the critical section");
    }
}

/// The emulator keying and DDC0 build's feature in the app (0142 Annex P addendum), and main.rs's
/// refusal of emu-keys with emu-ddc0 without it.
const EMU_KEYS_DDC0_APP: &str = "emu-keys-ddc0 = [\"emu-keys\", \"emu-ddc0\", \"g7250-radio/emu-keys-ddc0\"]";
const EMU_KEYS_DDC0_ONLY: &str = "#[cfg(all(feature = \"emu-keys\", feature = \"emu-ddc0\", not(feature = \"emu-keys-ddc0\")))]\ncompile_error!(";

/// 0142 Annex P addendum (openg7250, 15 Dec): the emulator keying and DDC0 build is its own build,
/// like its two parts: build.sh builds it in its own target dirs and folder out-emu-keys-ddc0/,
/// nothing of it reaches out/ or SHA256SUMS, its sums file is EMU-SHA256SUMS, the product image
/// check and the first-install tool refuse it, its BUILD.txt shows emu_keys_build and
/// emu_ddc0_build both true, its start log names it as emulator-only, and only it carries
/// ddc0_keyed_max 48. A release cannot get it: no default or dependency turns emu-keys-ddc0 on
/// (the two guards below count every line that names it).
#[test]
fn the_emulator_keying_and_ddc0_build_is_its_own_build_and_never_reaches_a_release_0142() {
    let root = firmware_root();
    let build = std::fs::read_to_string(root.join("build.sh")).unwrap();
    let all: Vec<&str> = build.lines().map(shell_code).collect();
    assert!(all.iter().any(|l| l.contains("--features emu-keys-ddc0 --target-dir target/emu-keys-ddc0)")), "its own check build");
    assert!(all.iter().any(|l| l.contains("--features emu-keys-ddc0,slot-b --target-dir target/emu-keys-ddc0-slot-b)")));
    const NAMES: [&str; 6] = ["emu-keys-ddc0", "$xout", "\"$xk", "\"$xa", "\"$xb", "$xm"];
    const READS: [&str; 3] = ["\"$out/g7250-app-a.elf\"", "\"$out/g7250-boot.bin\"", "\"$out/g7250-boot.elf\""];
    for l in all.iter().filter(|l| NAMES.iter().any(|n| l.contains(n))) {
        let rest = READS.iter().fold(l.to_string(), |r, x| r.replace(x, ""));
        assert!(!rest.contains("$out") && !rest.replace("EMU-SHA256SUMS", "").contains("SHA256SUMS"), "build.sh puts the emulator keying and DDC0 build into out/: {l}");
    }
    assert!(!all.iter().any(|l| l.contains("$out") && l.contains("target/emu-keys-ddc0")), "nothing of its target dirs reaches out/");
    for line in ["echo \"emu_keys_build: true\"", "echo \"emu_ddc0_build: true\"", "echo \"ddc0_keyed_max: 48\""] {
        // emu_keys_build: the keying, keying-and-DDC0 and threshold-mode keying folders (0150 (a)).
        let want = if line.contains("ddc0_keyed_max") { 1 } else if line.contains("emu_keys_build") { 3 } else { 2 };
        assert_eq!(all.iter().filter(|l| l.trim() == line).count(), want, "{line}");
    }
    assert!(build.contains("for mk in \"emu_keys_build: true\" \"emu_ddc0_build: true\" \"build_prf3: mode1\" \"build_pwr2: true\"; do\n    if ! grep -qx \"$mk\" \"$xout/BUILD.txt\"; then"), "build.sh checks both markers");
    assert!(build.contains("if python3 board/check-no-test-text.py \"$m\" > \"$xout/no-test-text.txt\" 2>&1; then"), "the product check refuses it");
    assert!(build.contains("if $tool first-install \"$xk.fi\" \"$out/g7250-boot.bin\" \"$xk.bin\" > \"$xk.fi.txt\" 2>&1; then"), "the first-install tool refuses it");
    let check = std::fs::read_to_string(root.join("board/check-no-test-text.py")).unwrap();
    assert!(check.contains("\"emu-keys-ddc0\","), "a test feature for the product check");
    let net: String = std::fs::read_to_string(root.join("board/app/src/net.rs")).unwrap().split_whitespace().collect();
    assert!(net.contains("#[cfg(feature=\"emu-keys-ddc0\")]{println!(\"app:TESTemu-keys-ddc0build:emulatoronly,neverforaradio;"), "its start log names it");
    let ddc = std::fs::read_to_string(root.join("crates/radio/src/ddc.rs")).unwrap();
    assert!(ddc.contains("pub const DDC0_KEYED_MAX_KSPS: u32 = if cfg!(feature = \"emu-keys-ddc0\") { 48 } else { 0 };"), "48 only in this build");
}

/// 0150 (a) (spec a2001de1, Annex P "Emulator threshold-mode keying build"; gate 264 N1): the
/// threshold-mode keying build is its own build, under Annex P's rules: never with emu-ddc0, built in
/// its own target dirs, its own folder and EMU-SHA256SUMS outside out/, the product check and the
/// first-install tool refusing it, its BUILD.txt markers (emu_keys_build, emu_keys_prf3_build,
/// build_prf3: mode0:1000) checked as written, the release's BUILD.txt never carrying its marker, and
/// its start log naming it; its P-RF-3 the only value it changes (calset.rs, host-tested).
#[test]
fn the_threshold_mode_keying_build_is_its_own_build_and_never_reaches_a_release_0150() {
    let root = firmware_root();
    let build = std::fs::read_to_string(root.join("build.sh")).unwrap();
    let all: Vec<&str> = build.lines().map(shell_code).collect();
    assert!(all.iter().any(|l| l.contains("--features emu-keys-prf3-mode0 --target-dir target/emu-keys-prf3)")), "its own check build");
    assert!(all.iter().any(|l| l.contains("--features emu-keys-prf3-mode0,slot-b --target-dir target/emu-keys-prf3-slot-b)")));
    const NAMES: [&str; 6] = ["emu-keys-prf3", "$tmout", "\"$tmk", "\"$tma", "\"$tmb", "$tmnm"];
    const READS: [&str; 3] = ["\"$out/g7250-app-a.elf\"", "\"$out/g7250-boot.bin\"", "\"$out/g7250-boot.elf\""];
    for l in all.iter().filter(|l| NAMES.iter().any(|n| l.contains(n))) {
        let rest = READS.iter().fold(l.to_string(), |r, x| r.replace(x, ""));
        assert!(!rest.contains("$out") && !rest.replace("EMU-SHA256SUMS", "").contains("SHA256SUMS"), "build.sh puts the threshold-mode keying build into out/: {l}");
    }
    assert!(!all.iter().any(|l| l.contains("$out") && l.contains("target/emu-keys-prf3")), "nothing of its target dirs reaches out/");
    for line in ["echo \"emu_keys_prf3_build: true\"", "echo \"build_prf3: mode0:1000\""] {
        assert_eq!(all.iter().filter(|l| l.trim() == line).count(), 1, "{line}");
    }
    assert!(build.contains("  for mk in \"emu_keys_build: true\" \"emu_keys_prf3_build: true\"; do\n    if ! grep -qx \"$mk\" \"$tmout/BUILD.txt\"; then"), "build.sh checks both markers");
    assert!(build.contains("if ! grep -qx \"build_prf3: mode0:1000\" \"$tmout/BUILD.txt\"; then"), "and its P-RF-3 line");
    assert!(build.contains("if grep -q \"emu_keys_prf3_build\" \"$out/BUILD.txt\"; then"), "the release never carries its marker");
    assert!(build.contains("(cd \"$tmout\" && shasum -a 256 BUILD.txt size.txt g7250-boot.elf \"$tmnm.elf\" \"$tmna.elf\" \"$tmna.bin\" \"$tmnb.elf\" \"$tmnb.bin\" > EMU-SHA256SUMS)"), "its own sums file");
    assert!(build.contains("if python3 board/check-no-test-text.py \"$m\" > \"$tmout/no-test-text.txt\" 2>&1; then"), "the product check refuses it");
    assert!(build.contains("if $tool first-install \"$tmk.fi\" \"$out/g7250-boot.bin\" \"$tmk.bin\" > \"$tmk.fi.txt\" 2>&1; then"), "the first-install tool refuses it");
    assert!(build.contains("cargo test --quiet -p g7250-radio --features prf3-mode0"), "its host tests");
    let main = std::fs::read_to_string(root.join("board/app/src/main.rs")).unwrap();
    assert!(main.contains("#[cfg(all(feature = \"emu-keys-prf3-mode0\", feature = \"emu-ddc0\"))]\ncompile_error!("), "never with emu-ddc0");
    let net: String = std::fs::read_to_string(root.join("board/app/src/net.rs")).unwrap().split_whitespace().collect();
    assert!(net.contains("#[cfg(feature=\"emu-keys-prf3-mode0\")]{println!(\"app:TESTemu-keysbuild:thresholdmode(0150):P-RF-3mode0,"), "its start log names it, in the form the product check refuses");
    let cal = std::fs::read_to_string(root.join("crates/radio/src/calset.rs")).unwrap();
    assert!(cal.contains("#[cfg(feature = \"prf3-mode0\")]\n        pub const P_RF_3: [u8; 9] = [0, 0, 0, 0x03, 0xE8, 0, 0, 0x75, 0x30];"), "Table P-4 00 000003E8 00007530");
    assert_eq!(cal.matches("feature = \"prf3-mode0\"").count(), 4, "only P-RF-3 changes: its two value arms (mode 1 not, mode 0) and its two test arms");
}

#[test]
fn emu_keys_is_its_own_build_and_never_reaches_a_release_or_measurement_build_0129() {
    // 0129 (a), item 1: the emulator keying build's feature is the build's own; a release and a
    // measurement build have no such feature and no path to it, and nothing of it is in out/ or
    // SHA256SUMS. So emu-keys is named, outside comments, only by its three definitions; no other
    // feature, default or dependency line turns it on; the safety crate refuses it with
    // measurement and with emulator-fpga-bus (the FPGA gate stays closed); build.sh builds it in
    // its own target dir and copies nothing of it into out/.
    let root = firmware_root();
    let want = [
        ("board/app/Cargo.toml", "emu-keys = [\"g7250-safety/emu-keys\", \"g7250-radio/emu-keys\"]"),
        ("crates/safety/Cargo.toml", "emu-keys = []"),
        ("crates/radio/Cargo.toml", "emu-keys = [\"g7250-safety/emu-keys\"]"),
        // The emulator keying and DDC0 build (0142 Annex P addendum).
        ("board/app/Cargo.toml", EMU_KEYS_DDC0_APP),
        ("crates/radio/Cargo.toml", "emu-keys-ddc0 = [\"emu-keys\"]"),
        // The emulator threshold-mode keying build (0150 (a)).
        ("board/app/Cargo.toml", "emu-keys-prf3-mode0 = [\"emu-keys\", \"g7250-radio/prf3-mode0\"]"),
        ("crates/radio/Cargo.toml", "prf3-mode0 = [\"emu-keys\"]"),
    ];
    let mut tomls = vec![root.join("Cargo.toml")];
    for d in ["crates", "board", "tools"] {
        for e in std::fs::read_dir(root.join(d)).unwrap() {
            let t = e.unwrap().path().join("Cargo.toml");
            if t.is_file() {
                tomls.push(t);
            }
        }
    }
    let mut seen = 0;
    for t in tomls.iter().filter(|t| t.is_file()) {
        let rel = t.strip_prefix(&root).unwrap().to_string_lossy().to_string();
        let text = std::fs::read_to_string(t).unwrap();
        for line in text.lines().map(|l| l.split('#').next().unwrap().trim()).filter(|l| l.contains("emu-keys")) {
            assert!(want.iter().any(|(f, l)| rel == *f && line == *l), "{rel} names emu-keys outside its definition: {line}");
            seen += 1;
        }
    }
    assert_eq!(seen, 7, "the three definitions, the two of the emulator keying and DDC0 build and the two of the threshold-mode keying build");
    let lib = std::fs::read_to_string(root.join("crates/safety/src/lib.rs")).unwrap();
    assert!(lib.contains("#[cfg(all(feature = \"emu-keys\", feature = \"measurement\"))]\ncompile_error!("), "emu-keys refused with measurement");
    // With emu-ddc0 only as the emulator keying and DDC0 build (0142 Annex P addendum).
    assert!(std::fs::read_to_string(root.join("board/app/src/main.rs")).unwrap().contains(EMU_KEYS_DDC0_ONLY), "emu-keys with emu-ddc0 only through emu-keys-ddc0");
    let build = std::fs::read_to_string(root.join("build.sh")).unwrap();
    let code: Vec<&str> = build.lines().map(shell_code).filter(|l| l.contains("emu-keys")).collect();
    assert!(code.iter().any(|l| l.contains("--features emu-keys --target-dir target/emu-keys")), "build.sh builds it on its own");
    for l in &code {
        assert!(!l.contains("$out") && !l.contains("SHA256SUMS"), "build.sh puts emu-keys into out/: {l}");
    }
    assert!(!build.lines().map(shell_code).any(|l| l.contains("$out") && l.contains("target/emu-keys")), "nothing of target/emu-keys reaches out/");
    let check = std::fs::read_to_string(root.join("board/check-no-test-text.py")).unwrap();
    assert!(check.contains("TEST_FEATURES = (\"test-compact-at-start\", \"test-fill-store\", \"prx2-candidate\", \"emu-keys\", \"emu-ddc0\", \"emulator-fpga-bus\", \"emu-keys-ddc0\", \"emu-keys-prf3-mode0\", \"prf3-mode0\")"), "its log lines must carry the TEST mark");
}

#[test]
fn emu_ddc0_is_its_own_build_and_never_reaches_a_release_or_measurement_build_0134() {
    // 0134 (a), item 1, as 0129 for emu-keys: the emulator DDC0 build's feature is the build's own.
    // emu-ddc0 is named, outside comments, only by its definition in the app, and the safety
    // crate's emulator-fpga-bus only by its own definition and that one line: no other feature,
    // default or dependency turns either on. The safety crate refuses emulator-fpga-bus with
    // measurement and with emu-keys; build.sh builds emu-ddc0 in its own target dir and copies
    // nothing of it into out/; the product image check knows both as test features.
    let root = firmware_root();
    let want = [
        ("board/app/Cargo.toml", "emu-ddc0 = [\"g7250-safety/emulator-fpga-bus\"]"),
        ("crates/safety/Cargo.toml", "emulator-fpga-bus = []"),
        ("board/app/Cargo.toml", EMU_KEYS_DDC0_APP),
    ];
    let mut tomls = vec![root.join("Cargo.toml")];
    for d in ["crates", "board", "tools"] {
        for e in std::fs::read_dir(root.join(d)).unwrap() {
            let t = e.unwrap().path().join("Cargo.toml");
            if t.is_file() {
                tomls.push(t);
            }
        }
    }
    let mut seen = 0;
    for t in tomls.iter().filter(|t| t.is_file()) {
        let rel = t.strip_prefix(&root).unwrap().to_string_lossy().to_string();
        let text = std::fs::read_to_string(t).unwrap();
        for line in text.lines().map(|l| l.split('#').next().unwrap().trim()).filter(|l| l.contains("emu-ddc0") || l.contains("emulator-fpga-bus")) {
            assert!(want.iter().any(|(f, l)| rel == *f && line == *l), "{rel} names emu-ddc0 or emulator-fpga-bus outside its definition: {line}");
            seen += 1;
        }
    }
    assert_eq!(seen, 3, "the two definitions and the emulator keying and DDC0 build's");
    let lib = std::fs::read_to_string(root.join("crates/safety/src/lib.rs")).unwrap();
    assert!(lib.contains("#[cfg(all(feature = \"emulator-fpga-bus\", feature = \"measurement\"))]\ncompile_error!("), "refused with measurement");
    assert!(std::fs::read_to_string(root.join("board/app/src/main.rs")).unwrap().contains(EMU_KEYS_DDC0_ONLY), "with emu-keys only through emu-keys-ddc0");
    let build = std::fs::read_to_string(root.join("build.sh")).unwrap();
    // build.sh's code with its shell comments cut where the shell starts one (shell_code; fw's N1),
    // and every line that names the build: the feature, its folder out-emu-ddc0, its target dirs and
    // the variables holding them ($ed, $dout, $dea, $deb, $da, $db; fw's N2).
    let all: Vec<&str> = build.lines().map(shell_code).collect();
    const NAMES: [&str; 9] = ["emu-ddc0", "emulator-fpga-bus", "out-emu-ddc0", "\"$ed", "$dout", "$dea", "$deb", "\"$da", "\"$db"];
    let code: Vec<&str> = all.iter().copied().filter(|l| NAMES.iter().any(|n| l.contains(n))).collect();
    assert!(code.iter().any(|l| l.contains("--features emu-ddc0 --target-dir target/emu-ddc0")), "build.sh builds it on its own");
    // Such a line may read out/'s release images (to compare and to pair with the boot stage), and
    // nothing else of out/: it never writes into out/ or its SHA256SUMS. Its own sums are
    // out-emu-ddc0/'s, EMU-SHA256SUMS (spec b4b9290).
    const READS: [&str; 3] = ["\"$out/g7250-app-a.elf\"", "\"$out/g7250-boot.bin\"", "\"$out/g7250-boot.elf\""];
    for l in &code {
        let rest = READS.iter().fold(l.to_string(), |r, x| r.replace(x, ""));
        assert!(!rest.contains("$out") && !rest.replace("EMU-SHA256SUMS", "").contains("SHA256SUMS"), "build.sh puts emu-ddc0 into out/: {l}");
    }
    assert!(!all.iter().any(|l| l.contains("$out") && l.contains("target/emu-ddc0")), "nothing of target/emu-ddc0 reaches out/");
    // Annex P "Emulator test builds" (spec b4b9290): each emulator folder's sums file is
    // EMU-SHA256SUMS, written in that folder only; no emulator folder holds a SHA256SUMS.
    let code = all;
    for dir in ["$eout", "$dout", "$xout"] {
        let sums: Vec<&&str> = code.iter().filter(|l| l.contains(&format!("(cd \"{dir}\" && shasum"))).collect();
        assert_eq!(sums.len(), 1, "one sums line for {dir}");
        assert!(sums[0].trim_end().ends_with("> EMU-SHA256SUMS)"), "{dir}: its sums file is EMU-SHA256SUMS: {}", sums[0]);
        assert!(!code.iter().any(|l| l.contains(&format!("{dir}/SHA256SUMS"))), "{dir} holds no SHA256SUMS");
    }
}

#[test]
fn the_emu_keys_key_path_checks_the_emulator_identity_before_any_step_0129() {
    // 0129 (a) item 2: the emulator keying build keys only with the emulator's identity present,
    // checked in the key path itself (BoardRf::key) at every key, before the key sequence runs;
    // absent, it keys nothing, re-applies the safe state and logs why. The board's two reads live
    // in emu_keys.rs, a module only the emu-keys build has; the addresses are named only in the
    // safety crate's emu_keys.rs.
    // The raw text, whitespace removed (code_lines blanks string literals, which these name).
    let main_rs: String = std::fs::read_to_string(firmware_root().join("board/app/src/main.rs")).unwrap().split_whitespace().collect();
    assert!(main_rs.contains("#[cfg(feature=\"emu-keys\")]modemu_keys;"), "the module only in emu-keys");
    let key = main_rs.find("fnkey(&mutself,permit:&KeyPermit<'_>)->bool{").expect("BoardRf::key");
    let body = &main_rs[key..];
    let check = body.find("#[cfg(feature=\"emu-keys\")]if!g7250_safety::emu_keys::may_key(emu_keys::identity_word()){letwas_pending=cortex_m::interrupt::free(|cs|{letmutr=KEY_RUN.borrow(cs).get();letp=r.pending();r.abandon();KEY_RUN.borrow(cs).set(r);p});ifemu_keys::note_not_keyed(){println!(\"app:TEST{}\",g7250_safety::emu_keys::NOT_KEYED);}").expect("the identity check in BoardRf::key");
    let run = body.find("run.start(&g7250_safety::keyseq::IN_FORCE,").expect("the key sequence");
    assert!(check < run, "the identity is checked before the key sequence");
    assert_eq!(main_rs.matches("emu_keys::identity_word()").count(), 2, "read by the key path and by relay_state");
    // Gate review 32, W1: relay_state writes chain A's simulated frame (SPI1 and PA11) only after
    // the identity check, which comes right before the transfer.
    let relay = main_rs.find("fnrelay_state(&mutself,state:g7250_safety::relays::PathState){").expect("BoardRf::relay_state");
    let rbody = &main_rs[relay..];
    let rcheck = rbody.find("#[cfg(feature=\"emu-keys\")]if!g7250_safety::emu_keys::may_key(emu_keys::identity_word()){return;}letok=spi1::shift_then(frame,safe::chain_a_latch_pulse);").expect("the identity check right before relay_state's SPI1 transfer");
    assert!(rcheck < rbody.find("spi1::shift_then(").unwrap() + 1, "before the transfer");
    for (f, code) in code_lines() {
        let path = f.to_string_lossy();
        for a in ["0x58024BFC", "0x5802_4BFC", "0x58024BF8", "0x5802_4BF8", "0x4737454D", "0x4737_454D"] {
            if code.contains(a) {
                assert!(path.ends_with("crates/safety/src/emu_keys.rs"), "{} names the emulator's words: {code}", f.display());
            }
        }
        if code.contains("emu_keys::") && path.contains("board/") {
            // cw_timer.rs: the keyer timer's element output (spec's item (2)).
            assert!(path.ends_with("board/app/src/main.rs") || path.ends_with("board/app/src/net.rs") || path.ends_with("board/app/src/emu_keys.rs") || path.ends_with("board/app/src/cw_timer.rs") || path.ends_with("board/common/src/emulator.rs"), "{} uses the emulator keying build's guard: {code}", f.display());
        }
    }
    let net: String = std::fs::read_to_string(firmware_root().join("board/app/src/net.rs")).unwrap().split_whitespace().collect();
    assert!(net.contains("#[cfg(feature=\"emu-keys\")]ifcrate::emu_keys::take_not_keyed(){server.log.push(now,format_args!(\"TEST{}\",g7250_safety::emu_keys::NOT_KEYED));}"), "the refusal is logged");
}

#[test]
fn release_and_measurement_builds_keep_both_main_rs_locks_only_emu_keys_replaces_them_0129() {
    // Coordinator, 10 Dec (0129 (a)): the two compile-time locks of main.rs stay as they are for
    // every release and measurement build; only the emulator keying build leaves them out, with an
    // assertion of its own that the key path checks the emulator's identity. So each lock is behind
    // exactly cfg(not(feature = "emu-keys")), nothing else gates it, and the emu-keys assertion and
    // its identity check are both there.
    let main_rs: String = std::fs::read_to_string(firmware_root().join("board/app/src/main.rs")).unwrap().split_whitespace().collect();
    for lock in ["!MEASURED.complete_for_tx(),\"calibratedbuild:firstwritetheA3.9akeysequence", "!g7250_safety::freeze::build_holds_its_part(),\"thebuildholdsitspartofthefreezerule"] {
        assert_eq!(main_rs.matches(lock).count(), 1, "the lock is there once: {lock}");
        let at = main_rs.find(lock).unwrap();
        assert!(main_rs[..at].ends_with("#[cfg(not(feature=\"emu-keys\"))]const_:()=assert!("), "the lock is gated by not(emu-keys) alone: {lock}");
    }
    assert!(main_rs.contains("#[cfg(feature=\"emu-keys\")]const_:()=assert!(EMU_KEYS_KEY_PATH_CHECKS_IDENTITY&&g7250_safety::freeze::build_holds_its_part()&&g7250_safety::keyseq::IN_FORCE.complete(),"), "emu-keys's own assertion");
    assert!(main_rs.contains("#[cfg(feature=\"emu-keys\")]constEMU_KEYS_KEY_PATH_CHECKS_IDENTITY:bool=true;"));
    assert!(main_rs.contains("#[cfg(feature=\"emu-keys\")]if!g7250_safety::emu_keys::may_key(emu_keys::identity_word())"), "and the check it names is in BoardRf::key");
    assert!(main_rs.contains("run.start(&g7250_safety::keyseq::IN_FORCE,timing.as_ref(),&mutBoardSequence,"), "the board keys with the facts in force");
    // fw-m2's N2: the HIS's RX-attenuator fact cannot land while TrAndRxAttenuator writes no chain B
    // frame (an unconditional assertion, in every build).
    let at = main_rs.find("const_:()=assert!(g7250_safety::keyseq::FACTS.rx_attenuator_tx.is_none(),").expect("the N2 assertion");
    assert!(!main_rs[..at].ends_with(")]"), "the N2 assertion is not behind a cfg");
    // The safety crate: IN_FORCE is the HIS's FACTS outside emu-keys.
    let facts: String = std::fs::read_to_string(firmware_root().join("crates/safety/src/facts_in_force.rs")).unwrap().split_whitespace().collect();
    assert!(facts.contains("#[cfg(not(feature=\"emu-keys\"))]pubconstIN_FORCE:PinFacts=crate::keyseq::FACTS;"));
    let keyseq: String = std::fs::read_to_string(firmware_root().join("crates/safety/src/keyseq.rs")).unwrap().split_whitespace().collect();
    assert!(keyseq.contains("pubusecrate::facts_in_force::IN_FORCE;"));
    let freeze: String = std::fs::read_to_string(firmware_root().join("crates/safety/src/freeze.rs")).unwrap().split_whitespace().collect();
    assert!(freeze.contains("#[cfg(not(feature=\"emu-keys\"))]pubconstBUILD_HOLDS:&[&str]=&[];"), "a release holds no part of the rule");
}

#[test]
fn only_the_emu_keys_build_marks_its_image_a_test_image_and_names_itself_at_start_0129() {
    // 0129 (a) item 2: the emulator keying build's image header marks it a test image, and its
    // start log names it. The mark is set at compile time from the feature alone (IMAGE_MARKS), the
    // boot stage never sets it, and only the header, the image tool and the app name it.
    let main_rs: String = std::fs::read_to_string(firmware_root().join("board/app/src/main.rs")).unwrap().split_whitespace().collect();
    // The emulator DDC0 build marks its image too (0134 (a) item 3).
    assert!(main_rs.contains("constIMAGE_MARKS:u8=ifcfg!(any(feature=\"emu-keys\",feature=\"emu-ddc0\")){header::MARK_TEST_IMAGE}else{0};"), "the mark from the features alone");
    assert!(main_rs.contains(".with_marks(IMAGE_MARKS),"), "the app's header carries it");
    let boot: String = std::fs::read_to_string(firmware_root().join("board/boot/src/main.rs")).unwrap().split_whitespace().collect();
    assert!(!boot.contains("with_marks") && !boot.contains("MARK_TEST_IMAGE"), "the boot stage is never a test image");
    for (f, code) in code_lines() {
        let path = f.to_string_lossy();
        // Host test files may mark synthetic images (crates/update/src/tests.rs).
        if (code.contains("MARK_TEST_IMAGE") || code.contains("with_marks(")) && !path.ends_with("/tests.rs") {
            assert!(path.ends_with("crates/layout/src/header.rs") || path.ends_with("board/app/src/main.rs"), "{} marks an image: {code}", f.display());
        }
    }
    let net: String = std::fs::read_to_string(firmware_root().join("board/app/src/net.rs")).unwrap().split_whitespace().collect();
    assert!(net.contains("#[cfg(feature=\"emu-keys\")]{println!(\"app:TESTemu-keysbuild:"), "the start line, printed");
    assert!(net.contains("server.log.push(crate::now_ms(),format_args!(\"TESTemu-keysbuild:"), "and logged");
    assert!(net.contains("#[cfg(feature=\"emu-ddc0\")]{println!(\"app:TESTemu-ddc0build:"), "the emu-ddc0 start line, printed");
    assert!(net.contains("server.log.push(crate::now_ms(),format_args!(\"TESTemu-ddc0build:"), "and logged");
    let check = std::fs::read_to_string(firmware_root().join("board/check-no-test-text.py")).unwrap();
    assert!(check.contains("b\"emu-keys build:\", b\"emu-ddc0 build:\"]"), "both start lines are product-image FORBID text");
}

#[test]
fn the_boot_stage_and_the_update_path_refuse_a_test_image_without_the_emulator_identity_0129() {
    // 0129 (a) item 2: "the boot and update paths refuse it outside the emulator where they can".
    // Every start, verify and judgement of an application slot goes through image::check_for with
    // the identity read now (g7250_board::emulator::present); image::check alone remains only for
    // the boot stage's own version (mgmt_init.rs).
    let raw = |p: &str| -> String { std::fs::read_to_string(firmware_root().join(p)).unwrap().split_whitespace().collect() };
    assert!(raw("board/boot/src/main.rs").contains("image::check_for(&mutio,Kind::Application,s.range(),APP_RAM,&mutsafe::boot_poll,g7250_board::emulator::present);"), "the boot stage asks only for a marked image (gate review 39, N1)");
    let upd = raw("board/app/src/update.rs");
    assert!(upd.contains("image::check_for(&mutio,ImageKind::Application,other.range(),APP_RAM,&mut||{},g7250_board::emulator::present)"));
    // After a good verify the judgement reuses the verify's check_for of the same slot, with the
    // same RAM range and identity (stage::Stager::take_checked; openg7250 on emu's 3683aa56 count).
    assert!(upd.contains("letchecked=self.u.stager.take_checked();self.u.judge_with(self.store.as_deref_mut(),checked);"));
    assert!(upd.contains("on_emulator:g7250_board::emulator::present}")&&upd.contains("app_ram:APP_RAM,"), "the verify's check uses the judgement's RAM range and identity");
    assert!(upd.contains("on_emulator:g7250_board::emulator::present}"), "a function, called only for a marked image");
    assert!(raw("crates/update/src/stage.rs").contains("image::check_for(io,header::Kind::Application,other.range(),run.app_ram,&mut||{},run.on_emulator)"));
    for (f, code) in code_lines() {
        let path = f.to_string_lossy();
        if code.contains("image::check(") && !path.contains("crates/update/src") {
            assert!(path.ends_with("board/app/src/mgmt_init.rs") && code.contains("ImageKind::BootStage"), "{} checks an application image without check_for: {code}", f.display());
        }
    }
    let em = raw("board/common/src/emulator.rs");
    assert!(em.contains("g7250_safety::emu_keys::may_key(w)"), "the identity judged by the one host-tested rule");
}

#[test]
fn the_emu_keys_step_log_is_never_compiled_into_a_release_or_measurement_build_t_a3_80() {
    // Coordinator, 10 Dec: the step queue (T-A3-80) is emu-keys only. In the safety crate every item
    // of it is behind cfg(any(test, feature = "emu-keys")); on the board every use is behind
    // cfg(feature = "emu-keys") (or in the module only emu-keys has), within the few lines above it.
    let safety = std::fs::read_to_string(firmware_root().join("crates/safety/src/emu_keys.rs")).unwrap();
    let lines: Vec<&str> = safety.lines().collect();
    for (i, l) in lines.iter().enumerate() {
        let t = l.trim_start();
        if ["pub enum Step", "pub struct StepQueue", "impl Step", "impl StepQueue", "impl Default for StepQueue", "pub enum Logged", "pub const STEP_QUEUE_LEN", "pub struct RfOffNotes", "impl RfOffNotes"].iter().any(|k| t.starts_with(k)) {
            let above: Vec<&str> = lines[..i].iter().rev().take(4).copied().collect();
            assert!(above.iter().any(|a| a.trim() == "#[cfg(any(test, feature = \"emu-keys\"))]"), "emu_keys.rs line {}: {t} is not behind the emu-keys cfg", i + 1);
        }
    }
    for f in ["board/app/src/main.rs", "board/app/src/net.rs"] {
        let src = std::fs::read_to_string(firmware_root().join(f)).unwrap();
        let lines: Vec<&str> = src.lines().collect();
        for (i, l) in lines.iter().enumerate() {
            let code = l.split("//").next().unwrap();
            if ["note_step(", "note_rf_off(", "note_rf_off_noop(", "note_rf_off_result(", "drain_steps("].iter().any(|k| code.contains(k)) {
                let above: Vec<&str> = lines[..i].iter().rev().take(6).copied().collect();
                assert!(above.iter().any(|a| a.trim() == "#[cfg(feature = \"emu-keys\")]"), "{f} line {}: the step log is not behind the emu-keys cfg: {}", i + 1, l.trim());
            }
        }
    }
}

#[test]
fn a_dropped_key_run_is_never_reasserted_and_the_net_task_wakes_at_the_settles_end_k1_k2() {
    // fw-m2's review of 1f205077: K1, no reassert while a key run was under way (in the
    // identity branch, as in the Err branch); K2, the net task's wake includes the settle's end.
    let main_rs: String = std::fs::read_to_string(firmware_root().join("board/app/src/main.rs")).unwrap().split_whitespace().collect();
    let id = main_rs.find("if!g7250_safety::emu_keys::may_key(emu_keys::identity_word()){letwas_pending=").expect("the identity branch");
    let body = &main_rs[id..id + main_rs[id..].find("returnfalse;}").unwrap()];
    assert!(body.contains("if!was_pending{safe::reassert();}") && body.matches("safe::reassert(").count() == 1, "reassert only without a run under way: {body}");
    assert!(main_rs.contains("Err(_)=>{if!was_pending{safe::reassert();}false}"), "the Err branch likewise");
    let net: String = std::fs::read_to_string(firmware_root().join("board/app/src/net.rs")).unwrap().split_whitespace().collect();
    assert!(net.contains("letwake=sleep_bound(p2,wake);"), "the wake at the settle's end (session::sleep_bound_us, host-tested)");
}

#[test]
fn the_emulator_image_folder_has_its_own_emu_sums_file_never_the_releases_name_b4b9290() {
    // Spec b4b9290 (Annex P "Emulator test builds"): each emulator image folder has its own sums
    // file, named EMU-SHA256SUMS so it is never taken for the release's SHA256SUMS.
    let build = std::fs::read_to_string(firmware_root().join("build.sh")).unwrap();
    let code: Vec<&str> = build.lines().map(shell_code).collect();
    assert!(code.iter().any(|l| l.contains("(cd \"$eout\" && shasum -a 256 ") && l.trim_end().ends_with("> EMU-SHA256SUMS)")), "out-emu-keys/ writes EMU-SHA256SUMS");
    // Every line that names the folder, by its variable or its name (fw's N2 on 20fd60e6), with
    // fw-m4's form (fw-m2's S1 on b106127d): EMU-SHA256SUMS taken out, no SHA256SUMS may be left,
    // whatever the redirect, path or tee; and no bare cd into the folder on its own line, after
    // which a later line's plain name would write there (S2).
    for l in &code {
        if l.contains("$eout") || l.contains("out-emu-keys") {
            assert!(!l.replace("EMU-SHA256SUMS", "").contains("SHA256SUMS"), "out-emu-keys/ names a sums file as the release's: {l}");
            assert!(!l.trim_start().starts_with("cd "), "a bare cd into out-emu-keys/: {l}");
        }
    }
}

/// A shell line without its comment: cut at a '#' at the line's start or after whitespace only, so
/// a '#' inside code (sed 's#a#b#', ${#var}) does not end the line (fw's N1 on 20fd60e6), and never
/// inside single or double quotes (fw-m2's S3 on b106127d). For build.sh's guards; fw-m4's
/// out-emu-ddc0/ guard takes the same at its merge.
fn shell_code(l: &str) -> &str {
    let b = l.as_bytes();
    let (mut single, mut double) = (false, false);
    for (i, c) in b.iter().enumerate() {
        match *c {
            b'\'' if !double => single = !single,
            b'"' if !single && (i == 0 || b[i - 1] != b'\\') => double = !double,
            b'#' if !single && !double && (i == 0 || b[i - 1].is_ascii_whitespace()) => return &l[..i],
            _ => {}
        }
    }
    l
}

#[test]
fn shell_code_cuts_a_comment_only_where_the_shell_starts_one() {
    assert_eq!(shell_code("# all comment"), "");
    assert_eq!(shell_code("echo a # comment"), "echo a ");
    assert_eq!(shell_code("sed 's#a#b#' x"), "sed 's#a#b#' x");
    assert_eq!(shell_code("n=${#var} # c"), "n=${#var} ");
    assert_eq!(shell_code("plain"), "plain");
    // Inside quotes a hash is not a comment (S3).
    assert_eq!(shell_code("echo \"a # b\" # c"), "echo \"a # b\" ");
    assert_eq!(shell_code("echo 'a # b' x"), "echo 'a # b' x");
    assert_eq!(shell_code("echo \"it's # in\" # out"), "echo \"it's # in\" ");
    assert_eq!(shell_code("echo \"a \\\" # still in\" # out"), "echo \"a \\\" # still in\" ");
}

#[test]
fn the_sums_guard_refuses_every_form_of_writing_the_releases_name_into_out_emu_keys_s1_s2() {
    // fw-m2's S1 and S2 on b106127d: the form above refuses these lines, each naming the folder.
    let bad = [
        "  shasum -a 256 x > \"$eout/SHA256SUMS\"",
        "  shasum -a 256 x >\"$eout\"/SHA256SUMS",
        "  (cd \"$eout\" && shasum -a 256 x > ./SHA256SUMS)",
        "  shasum -a 256 x | tee \"$here/out-emu-keys/SHA256SUMS\"",
        "  cd \"$eout\"",
        "cd out-emu-keys",
    ];
    for l in bad {
        let c = shell_code(l);
        let refused = c.replace("EMU-SHA256SUMS", "").contains("SHA256SUMS") || c.trim_start().starts_with("cd ");
        assert!(refused, "not refused: {l}");
    }
    let good = "  (cd \"$eout\" && shasum -a 256 BUILD.txt > EMU-SHA256SUMS)";
    assert!(!shell_code(good).replace("EMU-SHA256SUMS", "").contains("SHA256SUMS") && !shell_code(good).trim_start().starts_with("cd "));
}

#[test]
fn spi1_and_spi2_come_up_only_after_the_kernel_clock_mux_reads_as_set_23df38ce_trial() {
    // emu's trial of 23df38ce: the first SPI1 transfer (chain A's relay frame at the first PTT
    // edge) panicked in the embassy driver's bring-up, which reads RCC's SPI123SEL (and PERSEL
    // behind it) back and panics on a clock that is not running. Each owner checks the mux first
    // (main.rs spi123_clock_ok: SPI123SEL per_ck, PERSEL HSI, as clock_config sets them) and
    // refuses its first transfer otherwise, before any bring-up. Code only, comments cut
    // (board_code), the check inside the function that brings SPI up (fw-m2's G1 on a0558f5b).
    let main = board_code("app/src/main.rs");
    let ok = fn_body(&main, "pub(crate)fnspi123_clock_ok()");
    assert!(ok.contains("letok=sel==pac::rcc::vals::Saisel::PER&&per==pac::rcc::vals::Persel::HSI;"), "spi123_clock_ok checks both muxes");
    assert!(fn_body(&main, "fnclock_config()").contains("c.rcc.mux.persel=mux::Persel::HSI;c.rcc.mux.spi123sel=mux::Saisel::PER;"), "clock_config sets what spi123_clock_ok checks");
    const CHECK: &str = "ifmatches!(&*s,State::Kept(_))&&!crate::spi123_clock_ok(){returnfalse;}";
    for (f, func) in [("app/src/spi1.rs", "pubfnshift_then("), ("app/src/pa_dac.rs", "fnwrite_word(")] {
        let code = board_code(f);
        assert_eq!(code.matches("Spi::new").count(), 1, "{f}: one bring-up, of any Spi::new form");
        assert_eq!(code.matches("spi123_clock_ok()").count(), 1, "{f}: one check");
        let body = fn_body(&code, func);
        let check = body.find(CHECK).unwrap_or_else(|| panic!("{f}: no clock mux check in {func}"));
        let up = body.find("Spi::new").unwrap_or_else(|| panic!("{f}: the bring-up is not in {func}"));
        assert!(check < up, "{f}: the check comes before the bring-up");
    }
    // fw-m2's R1 on a0558f5b: RF_PATH_TEST's start gives PA11 its edge only after chain A's 0x00
    // was shifted out; refused, no edge and no outputs.
    let rf = board_code("app/src/rf_path.rs");
    let new = fn_body(&rf, "pubfnnew()->Option<Self>");
    assert!(new.starts_with("{if!crate::spi1::shift_then(0x00,||{}){returnNone;}safe::rf_path_chain_a_latch(true);"), "{new}");
}

#[test]
fn the_crest_factors_per_sample_work_runs_outside_the_duc_fifos_critical_section_a3_4c_b11_7() {
    // A3.4c's crest factor over every DUC sample (coordinator, on e0042a37): the per-sample power
    // is taken when a packet arrives, before the FIFO's lock (interrupts enabled, so DRDY is not
    // held off, B11.7); the FIFO's consume_into only adds each packet's stored max and sum.
    let fifo = code_of(&std::fs::read_to_string(firmware_root().join("crates/radio/src/duc_fifo.rs")).unwrap());
    let consume = fn_body(&fifo, "pubfnconsume_into(");
    // The last non-zero sample comes from the packet's power too (fw-m2's C1-a): no scan.
    for w in ["iq_power", "packet_power", "as_chunks", ".chunks(", "rposition"] {
        assert!(!consume.contains(w), "consume_into works per sample: {w}");
    }
    let p2 = board_code("app/src/p2.rs");
    // Under the lock only the push and its time (two reads of the cycle counter, the counts).
    assert!(p2.contains("letpower=g7250_radio::fwd_window::packet_power(p.get(4..g7250_radio::duc_fifo::PACKET_LEN).unwrap_or(&[]));let_=duc(|f|{lett0=g7250_board::flash::cycles_now();letr=f.push_with(p,now,power);crate::wakes::duc_lock(g7250_board::flash::cycles_now().wrapping_sub(t0));r});"), "the board takes the power before the lock");
    assert!(!p2.contains("f.push(p"), "no push that would take it inside the lock");
    // fw-m2's C1-b: the window (fwd, its 100-bin walk) under a thread-mode lock, never a critical
    // section, and walked only while keyed.
    let tel = board_code("app/src/telemetry.rs");
    assert!(tel.contains("staticFWD_WIN:embassy_sync::blocking_mutex::Mutex<embassy_sync::blocking_mutex::raw::ThreadModeRawMutex,"), "FWD_WIN behind a thread-mode lock");
    let get = fn_body(&tel, "pubfnfwd_window<R>(");
    assert!(get.contains("FWD_WIN.lock(") && !get.contains("free("), "{get}");
    assert!(fn_body(&tel, "pubfnlimits_step(").contains("ifkeyed{w.window(now)}else{None}"), "the walk only while keyed");
    // fw-m2's K1: the keyed edge before the reading and the window, in the same step.
    let step = fn_body(&tel, "pubfnlimits_step(");
    let (edge, walk) = (step.find("w.track_key(keyed,now);").expect("the edge in limits_step"), step.find("w.window(now)").unwrap());
    assert!(edge < walk, "the edge before the window");
}

#[test]
fn every_session_end_of_the_board_empties_the_duc_fifo_right_after_the_shared_end_t_a3_06() {
    // T-A3-06 (A3.6 after every session end; B10.7: the DUC FIFO emptied at every session end and
    // takeover; duc_fifo.rs a_session_end_empties_the_fifo_unkeyed_keyed_or_cw_keyed_t_a3_06):
    // p2.rs ends a session by regmap::end_session in three places (the Ended event, which
    // takeovers, watchdog ends, stops and link loss take; the update's start; an address change),
    // and each of them calls duc(|f|f.unkey()) in the same block.
    let p2 = board_code("app/src/p2.rs");
    assert_eq!(p2.matches("regmap::end_session(").count(), 3, "three session ends");
    const EMPTY: &str = "duc(|f|f.unkey());";
    let ended = "Event::Ended{owner,reason}=>";
    let at = p2.find(ended).expect("the Ended event's arm");
    let arm = block_at(&p2, at + ended.len());
    let update = fn_body(&p2, "pubfnenter_update(");
    let address = fn_body(&p2, "pubfnaddress_changed(");
    for (name, body) in [("Ended", arm), ("enter_update", update)] {
        assert!(body.contains("regmap::end_session(") && body.contains(EMPTY), "{name}: {body}");
    }
    let session = block_at(address, address.find("ifletSome(owner)=self.session.address_changed()").expect("the session's end"));
    assert!(session.find("regmap::end_session(").unwrap() < session.find(EMPTY).expect("address_changed empties it"), "{session}");
    let end = arm.find("regmap::end_session(").unwrap();
    assert!(arm[end..].contains(EMPTY), "the Ended arm empties it after the end");
}

#[test]
fn the_radio_resets_itself_only_on_a_commanded_reset_or_the_stop_path_never_to_clear_a_fault_t_a3_15() {
    // T-A3-15 (A3.5 "Clearing": the radio never resets itself to clear a fault; a fault clears by
    // FAULT_CLEAR or, class 2, by a reset from outside). The only software reset is
    // SCB::sys_reset; no code writes AIRCR otherwise. It is called in two places: main.rs's
    // commanded_reset (the reason line, then the word), reached from safe_reset (a management
    // command's reason, net.rs) and trial_limit (an unconfirmed trial, A1.8); and stop.rs, the
    // unexpected stop of A3.6 (processor fault vectors and the panic handlers), which is no fault
    // clear: its next start enters WDT_RESET_AT_START. No Reason is a fault.
    let mut files = std::collections::BTreeSet::new();
    let mut seen = 0;
    for (f, code) in code_lines() {
        seen += 1;
        let low = code.to_ascii_lowercase();
        assert!(!low.contains("aircr") && !low.contains("sysresetreq") && !low.contains("vectreset"), "{} writes AIRCR: {code}", f.display());
        if code.contains("sys_reset") {
            files.insert(f.strip_prefix(firmware_root()).unwrap().to_string_lossy().to_string());
        }
    }
    assert!(seen > 1000, "the scan read the firmware ({seen} lines)");
    assert_eq!(files.into_iter().collect::<Vec<_>>(), ["board/app/src/main.rs", "board/common/src/stop.rs"], "sys_reset only there");
    // main.rs: once, in commanded_reset, which only safe_reset and trial_limit call.
    let main_rs = board_code("app/src/main.rs");
    assert_eq!(main_rs.matches("sys_reset").count(), 1);
    assert!(fn_body(&main_rs, "fncommanded_reset(").ends_with("cortex_m::peripheral::SCB::sys_reset()}"));
    assert_eq!(main_rs.matches("commanded_reset(").count(), 3, "the definition and two calls");
    assert!(fn_body(&main_rs, "pubfnsafe_reset(").ends_with("commanded_reset(reason)}"));
    assert!(fn_body(&main_rs, "pubfntrial_limit(").contains("commanded_reset(Reason::TrialUnconfirmed);"));
    // safe_reset: only from net.rs's management paths (a reply's Later::Reset, its reset_wait, an
    // abandoned update); commanded_reset nowhere else.
    for (f, code) in code_lines() {
        let path = f.to_string_lossy();
        if code.contains("safe_reset(") {
            assert!(path.ends_with("board/app/src/net.rs") || path.ends_with("board/app/src/main.rs"), "{} calls safe_reset: {code}", f.display());
        }
        if code.contains("commanded_reset(") && !code.contains("set_commanded(") && !code.contains("clear_commanded(") && !code.contains("read_commanded(") {
            assert!(path.ends_with("board/app/src/main.rs"), "{} calls commanded_reset: {code}", f.display());
        }
    }
    let net = board_code("app/src/net.rs");
    assert_eq!(net.matches("safe_reset(").count(), 3);
    assert_eq!(net.matches("crate::safe_reset(mgmt,reason);").count(), 2);
    assert_eq!(net.matches("crate::safe_reset(mgmt,g7250_radio::mgmt::Reason::UpdateAbandoned);").count(), 1);
    // Each restart of the net task prints the step maxima risen since the last load line right
    // before it (mgmt::RisenSteps; emu on T-A1-94), the trial limit's when it is due.
    assert_eq!(net.matches("steps_before_reset(&mutsteps,&printed_steps,p2);crate::safe_reset(mgmt,").count(), 3);
    assert!(net.contains("ifcrate::update::trial_state().limit_due(crate::now_ms()){steps_before_reset(&mutsteps,&printed_steps,p2);}crate::trial_limit();"));
    assert!(net.contains("load_line(&mutchip,p2,&mutrx,&mutheld,&muthp_rx,&mutsteps,&server.stats);printed_steps=server.stats.steps;"), "what the load line printed");
    let write = code_of(&std::fs::read_to_string(firmware_root().join("crates/radio/src/mgmt/write.rs")).unwrap());
    let reason = block_at(&write, write.find("pubenumReason").expect("the Reason enum"));
    assert_eq!(reason, "{Restart,FactoryReset,Activated{slot:u8,version:u32},Rollback(super::Rollback),UpdateAbandoned,TrialUnconfirmed,}", "every reset reason is a command or the trial's end");
    // stop.rs: in reset_now and finish, reached only from the fault vectors' entry and stop(),
    // which only the panic handlers call.
    let stop = board_code("common/src/stop.rs");
    assert_eq!(stop.matches("sys_reset").count(), 2);
    for f in ["fnreset_now(", "fnfinish("] {
        assert!(fn_body(&stop, f).ends_with("cortex_m::peripheral::SCB::sys_reset()}"), "{f}");
    }
    assert_eq!((stop.matches("reset_now();").count(), stop.matches("finish(format_args!(").count()), (2, 2));
    let entry = fn_body(&stop, "fnfault_entry(");
    // stop() and A3.6 "Stall while keyed"'s stop_keyed_stall() share stop_with (gate's condition
    // (1) on KH1): only apply_at_reset behind its flag.
    let own = fn_body(&stop, "fnstop_with(code:&'staticstr,pins:bool)->!{");
    assert!(own.starts_with("{ifpins{crate::safe::apply_at_reset();}cortex_m::interrupt::disable();"), "only the pins behind the flag");
    assert_eq!(fn_body(&stop, "pubfnstop(code:&'staticstr)->!{"), "{stop_with(code,true)}");
    assert_eq!(fn_body(&stop, "pubfnstop_keyed_stall()->!{"), "{stop_with(g7250_safety::kept::KEYED_STALL_STOP,false)}");
    for body in [entry, own] {
        assert!(body.contains("reset_now();") && body.contains("finish(format_args!(\"restart:"), "{body}");
    }
    let mut stops = 0;
    for (f, code) in code_lines() {
        if code.contains("stop::stop(") {
            stops += 1;
            let file = f.strip_prefix(firmware_root().join("board")).unwrap().to_string_lossy().to_string();
            let c = board_code(&file);
            assert_eq!(c.matches("stop::stop(").count(), c.matches("g7250_board::stop::stop(\"panic\")").count(), "{file}: only the panic handler");
        }
    }
    assert_eq!(stops, 3, "the panic handlers of the app, the boot stage and f1");
}

#[test]
fn the_local_ptt_and_key_inputs_ph6_ph3_ph4_are_never_read_nor_configured_t_a3_58() {
    // T-A3-58 (A3.7; decision 0030; [HIS] HIS 85): v1.0 keys nothing from the local PTT input PH6
    // and the KEY contacts PH3, PH4. No code names them as pins; the safe-state table lists them
    // only as left untouched (so no code configures them); no EXTI line of theirs (3, 4, 6) is
    // named; the GPIO input register is read only by the FPGA bus (GPIOE) and the TX path check
    // over its six pins, none on port H 3, 4, 6; the one EXTI input is the CH394's INT# on PC13.
    let mut seen = 0;
    for (f, code) in code_lines() {
        seen += 1;
        let path = f.to_string_lossy();
        // The one exception: main.rs masks the vectors of lines 3, 4 and 9-5 at start, so they
        // cannot run (A3.6's layout; every_exti_vector_the_hal_enables_is_masked_or_has_its_layout_priority
        // pins the list); masking them names no pin and configures no line.
        let masked = path.ends_with("board/app/src/main.rs") && ["embassy_stm32::interrupt::EXTI3 as u32,", "embassy_stm32::interrupt::EXTI4 as u32,", "embassy_stm32::interrupt::EXTI9_5 as u32,"].contains(&code.trim());
        for tok in code.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
            let t = tok.to_ascii_uppercase();
            assert!(masked || !["PH3", "PH4", "PH6", "EXTI3", "EXTI4", "EXTI6", "EXTI9_5"].contains(&t.as_str()), "{} names {tok}: {code}", f.display());
        }
        // The one pin read through embassy: the CH394 INT# on PC13, its own wait in net.rs
        // (Ch394Int, keyed 48's M1, in place of embassy's ExtiInput).
        let int_pin = path.ends_with("board/app/src/net.rs") && (code.trim() == "let pin = Input::new(pin, Pull::Up);" || code.trim() == "if self.pin.is_low() { core::task::Poll::Ready(()) } else { core::task::Poll::Pending }");
        for w in ["is_high(", "is_low(", "Input::new(", "Flex::new("] {
            assert!(!code.contains(w) || int_pin, "{} reads a pin through embassy: {code}", f.display());
        }
        assert!(!code.contains("ExtiInput"), "{}: embassy's EXTI input is not used (M1): {code}", f.display());
        if code.contains(".idr()") {
            assert!(path.ends_with("board/app/src/fpga.rs") || path.ends_with("board/common/src/safe.rs"), "{} reads a GPIO input register: {code}", f.display());
        }
        let squeezed: String = code.split_whitespace().collect();
        for pin in ["(H,3", "(H,4", "(H,6"] {
            if squeezed.contains(pin) {
                assert!(path.ends_with("crates/safety/src/safe_state.rs"), "{} names {pin}): {code}", f.display());
            }
        }
    }
    assert!(seen > 1000, "the scan read the firmware ({seen} lines)");
    // Configuration too (fw-m2's G1 on 83c910a8): outside the vendored HAL, port H's registers
    // are named only by the safe state (safe.rs's port map, safe_state.rs's table), an EXTI
    // source is selected only by fpga.rs (set_exti), and an EXTI line is set only for DRDY.
    let (mut gpioh, mut exti_sel, mut lines) = (0, 0, 0);
    for (f, code) in code_lines() {
        let path = f.to_string_lossy();
        if path.contains("board/vendor/") {
            continue;
        }
        let squeezed: String = code.split_whitespace().collect();
        if squeezed.contains("GPIOH") || squeezed.contains("Port::H") {
            gpioh += 1;
            assert!(path.ends_with("board/common/src/safe.rs") || path.ends_with("crates/safety/src/safe_state.rs"), "{} names port H's registers: {code}", f.display());
        }
        if squeezed.contains("set_exti(") {
            exti_sel += 1;
            // fpga.rs: line 10 from port E (DRDY); net.rs: line 13 from port C (the CH394 INT# on
            // PC13, Ch394Int; keyed 48's M1). Port H (7) never.
            assert!(path.ends_with("board/app/src/fpga.rs") || (path.ends_with("board/app/src/net.rs") && squeezed.contains(".exticr(3).modify(|w|w.set_exti(1,2));")), "{} selects an EXTI source: {code}", f.display());
        }
        for (i, _) in squeezed.match_indices("set_line(") {
            lines += 1;
            assert!(squeezed[i..].starts_with("set_line(DRDY,") || (path.ends_with("board/app/src/rx.rs") && squeezed[i..].starts_with("set_line(crate::fpga::DRDY,true)")) || (path.ends_with("board/app/src/net.rs") && squeezed[i..].starts_with("set_line(LINE,")), "{} sets an EXTI line other than DRDY and the INT#'s: {code}", f.display());
        }
    }
    assert!(gpioh >= 1 && exti_sel >= 1 && lines >= 1, "controls: the safe state's port H, fpga.rs's EXTI ({gpioh}, {exti_sel}, {lines})");
    let main_rs = board_code("app/src/main.rs");
    assert!(main_rs.contains("int:p.PC13,int_exti:p.EXTI13"), "the CH394's INT# on PC13");
    // net.rs's LINE is the INT#'s line 13 (fpga_gate::CH394_INT_LINE), not 3, 4 or 6.
    assert!(board_code("app/src/net.rs").contains("constLINE:usize=g7250_safety::fpga_gate::CH394_INT_LINEasusize;"));
    assert!(std::fs::read_to_string(firmware_root().join("crates/safety/src/fpga_gate.rs")).unwrap().contains("pub const CH394_INT_LINE: u32 = 13;"));
    // The table: the three only as LeaveUntouched (the tests below its cfg(test) may name them).
    let safe_state = std::fs::read_to_string(firmware_root().join("crates/safety/src/safe_state.rs")).unwrap();
    let table = &safe_state[..safe_state.find("#[cfg(test)]").expect("the tests")];
    let mut rules = 0;
    for line in table.lines().map(|l| l.split("//").next().unwrap()) {
        let squeezed: String = line.split_whitespace().collect();
        if ["(H,3", "(H,4", "(H,6"].iter().any(|p| squeezed.contains(p)) {
            rules += 1;
            assert!(squeezed.starts_with("r(H,") && squeezed.contains(",LeaveUntouched,"), "only left untouched: {line}");
        }
    }
    assert_eq!(rules, 3, "PH6, PH3, PH4 each listed once");
    let tx_path = table.lines().find(|l| l.contains("pub const TX_PATH_PINS")).expect("TX_PATH_PINS");
    let squeezed: String = tx_path.split_whitespace().collect();
    assert!(!["(H,3", "(H,4", "(H,6"].iter().any(|p| squeezed.contains(p)), "not judged by the TX path check: {tx_path}");
    // safe.rs reads the input register once, in the TX path check, over txpath::PINS.
    let safe = board_code("common/src/safe.rs");
    assert_eq!(safe.matches(".idr()").count(), 1);
    assert!(fn_body(&safe, "pubfntx_path_mismatch(").contains("for(port,pin,high)inPINS{"));
    assert!(fn_body(&safe, "pubfntx_path_mismatch(").contains(".idr()"));
    // fpga.rs: GPIOE only (its EXTI: line DRDY, 10).
    let fpga = board_code("app/src/fpga.rs");
    assert!(fpga.contains("constDRDY:usize=10;"));
    for (i, _) in fpga.match_indices("set_line(") {
        assert!(fpga[i..].starts_with("set_line(DRDY,"), "fpga.rs's EXTI line is DRDY's");
    }
    for (i, _) in fpga.match_indices(".idr()") {
        let before = &fpga[..i];
        assert!(before.ends_with("pac::GPIOE") || (before.ends_with("*b=g") && fn_body(&fpga, "pubfnread(").contains("letg=pac::GPIOE;")), "fpga.rs reads GPIOE only");
    }
}

#[test]
fn the_boot_stage_s_supply_fault_only_prints_reasserts_and_refreshes_before_any_flash_or_network_t_a3_59() {
    // T-A3-59 (A3.5a; 0040): on a supply mismatch or time-out the boot stage stays in
    // supply_fault: the line of A3.5a once per second (console::write_bytes, ten 100 ms waits),
    // the safe state reasserted (CH394 RST# PB5 held low by its rule, never released here) and
    // the watchdog refreshed; nothing else is called and it never returns. It is entered before
    // the watchdog start, the store, the raw flash and the jump; the boot stage has no network.
    let boot = board_code("boot/src/main.rs");
    let body = fn_body(&boot, "fnsupply_fault(o:g7250_safety::supply::Outcome)->!");
    let mut calls = Vec::new();
    for (i, _) in body.match_indices('(') {
        let name: String = body[..i].chars().rev().take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == ':').collect::<Vec<_>>().into_iter().rev().collect();
        if !name.is_empty() {
            calls.push(name);
        }
    }
    assert_eq!(calls, ["g7250_safety::supply::fault_line", "unwrap_or", "console::write_bytes", "console::wait_100ms", "safe::reassert", "wdg::refresh"], "{body}");
    assert!(body.contains("loop{console::write_bytes(&line[..n]);for_in0..10{console::wait_100ms();safe::reassert();wdg::refresh();}}"), "once per second, forever: {body}");
    assert!(!body.contains("return") && !body.contains("break"), "never leaves");
    let main = fn_body(&boot, "fnmain()");
    let fault = main.find("o=>supply_fault(o),").expect("the supply's fault");
    for later in ["wdg::start();", "RawFlash::new(", "Store::open(", "jump(", "boot_check_handover("] {
        let at = main.find(later).unwrap_or_else(|| panic!("{later} in main"));
        assert!(fault < at, "{later} after the supply check");
    }
    let low = boot.to_ascii_lowercase();
    for w in ["ch394", "spi6", "udp", "net::", "pb5"] {
        assert!(!low.contains(w), "the boot stage names {w}");
    }
    let rules = std::fs::read_to_string(firmware_root().join("crates/safety/src/safe_state.rs")).unwrap();
    assert!(rules.contains("r(B, 5, DriveLow, \"CH394 RST# held"), "RST# low by the safe state");
}

#[test]
fn no_key_and_no_fpga_transmit_enable_while_rf_off_is_owed_and_an_arm_reads_the_fault_t_a3_80() {
    // T-A3-80 (e), (g) (A3.9a item 1c; A3.5): while RF off is owed (the fixture makes it fail),
    // BoardRf::key refuses first, before any key step; the FPGA's transmit enable has one path,
    // fpga_step(TxEnable) in key_step (a no-op in the emu-keys build), reached only from the key
    // run BoardRf::key starts; RF off's own retry writes key_frame(false) only. The failure enters
    // INTERNAL_ERROR (rf-off), and the arm context reads the fault (regmap.rs
    // after_internal_error_every_arm_is_refused_in_fault_and_fault_clear_cannot_lift_it_t_a3_80).
    let main_rs = board_code("app/src/main.rs");
    let key = fn_body(&main_rs, "fnkey(&mutself,permit:&KeyPermit<'_>)->bool");
    assert!(key.starts_with("{ifunkey_run(|u|u.pending()||u.rf_off_owed()){returnfalse;}"), "the refusal comes first: {key}");
    let start = "run.start(&g7250_safety::keyseq::IN_FORCE,timing.as_ref(),&mutBoardSequence,";
    assert_eq!(main_rs.matches(start).count(), 1, "one key run start");
    assert!(key.contains(start));
    assert_eq!(main_rs.matches("&mutBoardSequence").count(), 3, "the key run, the unkey run's start and its poll");
    assert!(main_rs.contains("u.start(&mutBoardSequence,") && main_rs.contains("u.poll(&mutBoardSequence,"));
    assert_eq!(main_rs.matches("fpga_step(FpgaStep::TxEnable)").count(), 1);
    assert!(fn_body(&main_rs, "fnkey_step(").contains("fpga_step(FpgaStep::TxEnable)"));
    assert!(fn_body(&main_rs, "fnfpga_step(").contains("FpgaStep::TxEnable=>rx::key_frame(true),"));
    // (A string of main.rs names rx::key_frame(false) as well: the count is of true only.)
    assert_eq!(main_rs.matches("rx::key_frame(true)").count(), 1, "one transmit-enable write");
    assert!(fn_body(&main_rs, "fnrf_off(&mutself)->bool").contains("rx::key_frame(false)"));
    // Every call of rx's key_frame (a whole-token `key_frame(` that is no method and no other
    // definition) is main.rs's `rx::key_frame(`.
    for (f, code) in code_lines() {
        let path = f.to_string_lossy();
        for (i, _) in code.match_indices("key_frame(") {
            let before = &code[..i];
            if before.ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_' || c == '.') || before.trim_end().ends_with("fn") {
                continue;
            }
            assert!(path.ends_with("board/app/src/main.rs") && before.ends_with("rx::"), "{} calls key_frame: {code}", f.display());
        }
    }
    let unkey = fn_body(&main_rs, "fnunkey(&mutself)");
    assert!(unkey.contains("fault::raise_internal(g7250_safety::fault::internal::RF_OFF);"), "the failure enters INTERNAL_ERROR");
    let p2 = board_code("app/src/p2.rs");
    assert!(fn_body(&p2, "fnarm_ctx(").contains("in_fault:self.regs.faults.active(),"), "the arm reads the fault");
}

#[test]
fn the_sensor_conversion_never_runs_with_interrupts_masked_so_the_drdy_service_is_not_held_off() {
    // emu's trace on dc8b8d3c: limits_input under cortex_m::interrupt::free (P-SEN-1 and P-SEN-6
    // copied and applied at every P2 tick, 20 to 24 µs masked) held the DRDY interrupt off past
    // the next edge, a late service and a lost DDC0 packet about 240 times a second at 48 kS/s.
    // The laws are thread-mode mutexes (telemetry.rs ThreadMutex), and no critical section takes
    // the conversion or the laws.
    let mut statics = 0;
    for (f, code) in code_lines() {
        if code.contains("limits_input(") || code.contains("sensor_cal") {
            assert!(!code.contains("free(") && !code.contains("critical_section::with"), "{} converts a reading with interrupts masked: {code}", f.display());
        }
        if f.ends_with("board/app/src/telemetry.rs") && (code.contains("static CAL:") || code.contains("static P6:")) {
            assert!(code.contains("ThreadMutex<"), "{}: the laws are not a thread-mode mutex: {code}", f.display());
            statics += 1;
        }
        if f.ends_with("board/app/src/telemetry.rs") {
            assert!(!code.contains("CAL.borrow(") && !code.contains("P6.borrow("), "{}: the laws taken in a critical section: {code}", f.display());
        }
    }
    assert_eq!(statics, 2, "CAL and P6 found in telemetry.rs");
}

#[test]
fn only_write_dest_names_the_ch394_destination_registers_so_its_cache_sees_every_write() {
    // fw-m2's N1, G1 and R1 on ba4165fa, 151cae17 and 2ea898dd: Ch394's destination cache (dest)
    // is right only if every write of Sn_DIPR and Sn_DPORT goes through write_dest.
    // - In every board and crate code line (Ch394::write is pub, so the board could write them):
    //   the names DIPR and DPORT, as whole words, bare or qualified, only on their const lines in
    //   the driver and inside write_dest (one use each).
    // - In the driver: the addresses as literals (0x000C, 0x0010) only on those const lines, and
    //   no socket register access by a literal address at all (whitespace stripped first).
    let lib = std::fs::read_to_string(firmware_root().join("crates/ch394/src/lib.rs")).unwrap();
    let start = lib.find("fn write_dest(").expect("write_dest");
    let body = &lib[start..start + lib[start..].find("\n    }\n").expect("the end of write_dest")];
    let word = |code: &str, w: &str| {
        code.match_indices(w).any(|(i, _)| {
            let before = code[..i].chars().next_back().is_none_or(|c| !(c.is_ascii_alphanumeric() || c == '_'));
            let after = code[i + w.len()..].chars().next().is_none_or(|c| !(c.is_ascii_alphanumeric() || c == '_'));
            before && after
        })
    };
    let (mut in_body, mut consts) = (0, 0);
    for (f, code) in code_lines() {
        let in_driver = f.to_string_lossy().contains("crates/ch394/src/");
        let is_const = in_driver && (code.contains("pub const DIPR: u16") || code.contains("pub const DPORT: u16"));
        consts += is_const as usize;
        for w in ["DIPR", "DPORT"] {
            if word(&code, w) && !is_const {
                assert!(in_driver && body.contains(code.trim()), "{w} named outside write_dest, in {}: {code}", f.display());
                in_body += 1;
            }
        }
        if !in_driver {
            continue;
        }
        let tight: String = code.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_ascii_lowercase();
        if !is_const {
            assert!(!tight.contains("0x000c") && !tight.contains("0x0010"), "a destination register by its address: {code}");
        }
        for (i, _) in tight.match_indices("sock_reg(") {
            let rest = &tight[i..];
            if let Some(j) = rest.find("),") {
                let arg = &rest[j + 2..];
                assert!(!arg.starts_with("0x") && !arg.starts_with(|c: char| c.is_ascii_digit()), "a socket register by a literal address: {code}");
            }
        }
    }
    assert_eq!(consts, 2, "the two const lines");
    assert_eq!(in_body, 2, "one use each, in write_dest");
}

/// B9.4 (f5c1b683; fw-m2's T1): while keyed the net task wakes at the status clock's next due time,
/// not only at the 2 ms tick. Without the wake every host test still passes and the keyed status
/// gaps are back to 2 ms and more (emu on 736638d5), so it is pinned here: the sleep's timer is
/// the wake, which is the tick's due time or, keyed with an owner, the status clock's next due
/// time in µs if sooner, taken after every other deadline.
#[test]
fn the_net_task_wakes_at_the_keyed_status_due_time_b9_4() {
    let net = board_code("app/src/net.rs");
    let wake = "letwake=embassy_time::Instant::from_millis(due);letwake=p2.status_due_us().map_or(wake,|t|wake.min(embassy_time::Instant::from_micros(t)));";
    assert_eq!(net.matches(wake).count(), 1, "the wake from the tick's due time and the status clock");
    let at = net.find(wake).unwrap();
    let last_deadline = net.find("letdue=ifreset_wait.is_some(){due.min(now+1)}else{due};").expect("the reset wait's deadline");
    assert!(last_deadline < at, "the wake after the last deadline");
    let sleep = "select3(int.wait_for_low(),Timer::at(wake),crate::fault::WAKE.wait())";
    assert_eq!(net.matches(sleep).count(), 1, "the sleep's timer is the wake");
    assert!(at < net.find(sleep).unwrap(), "the wake before the sleep");
    // The 2 ms wait while DHCP has socket 7 takes the same keyed due time.
    let dhcp = "letdue=crate::now()+embassy_time::Duration::from_millis(2);letdue=p2.status_due_us().map_or(due,|t|due.min(embassy_time::Instant::from_micros(t)));";
    assert_eq!(net.matches(dhcp).count(), 1, "the DHCP wait's due time with the status clock");
    assert!(net.find(dhcp).unwrap() < net.find("select3(int.wait_for_low(),Timer::at(due),crate::fault::WAKE.wait())").expect("the DHCP wait"));
    // The other two: a reply's 1 ms wait (gate 531 N1) and the receive error pause, each through
    // sleep_bound (T-A3-76 on 987f7d80).
    assert_eq!(net.matches("Timer::at(").count(), 4, "no other timer in the net task's sleeps");
    let p2 = board_code("app/src/p2.rs");
    let due = fn_body(&p2, "pubfnstatus_due_us(&self)->Option<u64>{");
    assert!(due.contains("self.session.owner().is_some().then(||self.status_clock.next_due_us(self.transmitting()))"), "with an owner: the clock's next due time, keyed or not");
    let p2 = board_code("app/src/p2.rs");
    assert_eq!(fn_body(&p2, "fntransmitting(&self)->bool{"), "{self.was_keyed||self.key.keyed_or_keying()}", "from the key, its relay settle and key sequence included (0139 point 3; emu ek26)");
    // Inside a pass, the status clock before every entry of P2_PASS (T-B9-01, emu on 1aa884f7: a
    // pass reading two DUC I&Q datagrams lasts over 1 ms; radio's telemetry test
    // keyed_status_packets_hold_1_ms_through_a_pass_reading_two_full_duc_iq_datagrams_t_b9_01).
    let pass = net.find("for(s,per_pass)ing7250_radio::session::P2_PASS{").expect("the P2 pass");
    let entry = block_at(&net, pass);
    let keyed = "p2.status_keyed(&mutchip);";
    assert_eq!(net.matches(keyed).count(), 1, "one status check in net.rs");
    let check = entry.find(keyed).expect("the status check inside the P2_PASS loop");
    let reads = entry.find("for_in0..per_pass{").expect("the entry's reads");
    assert!(check < reads, "the status check before the entry's reads, at every entry");
    assert!(!entry[..check].contains("for_in0..per_pass{"), "not inside an entry's reads");
}

/// T-A1-35 (emu ek22 on 1aa884f7): every address change of Table A3-1 event 9 (Set IP, a
/// management network change, a DHCP renewal with another address, the lease's end, DHCPNAK, a
/// conflict) goes through net.rs's address_change: the session ends, then the old address stays
/// until RF is gone, at most t_reset_wait (A1.11a; A3.9a items 1, 1a; radio's mgmt test
/// an_address_change_proceeds_only_once_rf_is_gone_or_at_t_reset_wait_a1_11a_t_a1_35). The DHCP
/// step only hands a new address to its caller, which takes it after the wait.
#[test]
fn the_duc_takes_its_samples_before_the_silence_check_and_the_limits_of_the_pass_a3_9a_6_emu_ek26() {
    // emu ek26 on 7b0495ca (T-A3-73): the FIFO refilled at 20.268066 after about 8 ms empty, and
    // fault 10 came at 20.269669: the pass judged "RF while not keyed" on the last non-zero
    // sample before it let the DUC take the refill.
    let p2 = board_code("app/src/p2.rs");
    let tick = fn_body(&p2, "pubfntick_limits(&mutself,chip:&mutChip,now:u64){");
    let take = tick.find("f.consume_into(now,Some(w));").expect("the DUC takes the host's I&Q");
    let silent = tick.find("f.silent_since(now.saturating_sub(1))").expect("the silence check");
    let ended = tick.find("self.key.iq_rf_ended(t);").expect("t_blank from the last non-zero sample");
    let limits = tick.find("crate::telemetry::limits_step(").expect("the limits");
    assert!(take < silent && silent < ended && ended < limits, "take, then silence, then t_blank's start, then the limits");
    assert_eq!(tick.matches("consume_into(").count(), 1, "one take per pass");
    assert!(tick.contains("letkeyed=self.was_keyed;"), "the take follows was_keyed (it may run before track_key sees the edge: the window takes bins from key_ms on, K1)");
}

#[test]
fn at_t_reset_wait_with_rf_not_gone_the_fault_is_entered_and_pushed_before_the_wait_returns_a3_9a_1a_f1() {
    // fw-m2's F1 on dcdf63ab: the wait returned at its bound before the unkey run's own bound
    // raised RF_NOT_KEYED, so the store write and the OK reply came with RF present and no fault.
    let net = board_code("app/src/net.rs");
    let rf = fn_body(&net, "asyncfnrf_gone_wait(chip:&mutChip,p2:&mutcrate::p2::P2,since:u64)->bool{");
    let fallback = "ifgone{returntrue;}for_in0..BOUND_PASSES{p2.rf_off_pass(crate::now_ms());ifcrate::fault::now().active()||crate::rf_gone_for_reset(p2.key.keyed().is_some()||p2.tx.keyed().is_some()){break;}crate::after_ms(1).await;}p2.sync_faults(chip,crate::now_ms());returncrate::rf_gone_for_reset(";
    assert!(rf.contains(fallback), "passes past the bound until the fault or RF gone, then sync_faults, before returning");
    assert_eq!(rf.matches("return").count(), 2, "no other way out");
    assert!(net.contains("constBOUND_PASSES:u32=10;"), "at least a pass past the unkey run's bound");
    let main = board_code("app/src/main.rs");
    // In us, as the run's start (T-A3-76).
    assert!(main.contains("UnkeyPoll::AtBound{..}=unkey_run(|u|u.poll(&mutBoardSequence,crate::now().as_micros(),fwd_mw)){fault::raise(g7250_safety::fault::code::RF_NOT_KEYED);"), "the pass's unkey poll raises it at the bound");
}

#[test]
fn a_set_config_while_armed_runs_the_unkey_to_rf_gone_before_its_store_write_b2_3_emu_ek23() {
    // emu ek23 on b95e09d2 (T-A1-30, C-3 change): the drop 0.135 ms after drive 0, then the bias
    // at 0 and SEND released together 1.328 s later: the store write's erase stalled the unkey.
    let net = board_code("app/src/net.rs");
    let pre = "letdisarm=matchserver.effects.first(){Some(g7250_radio::mgmt::Effect::DisarmForMaintenance)=>Some(g7250_safety::tx::DropReason::Maintenance),Some(g7250_radio::mgmt::Effect::DisarmForAddressChange)=>Some(g7250_safety::tx::DropReason::SessionChanged),_=>None,};ifletSome(r)=disarm{letsince=crate::now_ms();p2.disarm_with(r,&mutchip,since);if!rf_gone_wait(&mutchip,p2,since).await{";
    let at = net.find(pre).expect("the disarm and the wait for RF gone");
    let effects = net.find("foreinserver.take_effects(){").expect("the effects loop");
    assert!(at < effects && !net[at..effects].contains("apply_stored"), "before any store write");
    assert_eq!(net.matches("foreinserver.take_effects(){").count(), 1, "one effects loop");
}

#[test]
fn every_address_change_waits_for_rf_gone_before_the_new_address_a1_11a_t_a1_35() {
    let net = board_code("app/src/net.rs");
    assert_eq!(net.matches("p2.address_changed(").count(), 1, "the session end of an address change only in address_change");
    let wait = fn_body(&net, "asyncfnaddress_change(chip:&mutChip,p2:&mutcrate::p2::P2){");
    assert!(
        wait.starts_with("{letsince=crate::now_ms();p2.disarm_with(g7250_safety::tx::DropReason::SessionChanged,chip,since);ifp2.events_waiting(){crate::after_ms(1).await;p2.flush_before_reply(chip,crate::now_ms());}p2.address_changed(chip,since);if!rf_gone_wait(chip,p2,since).await{"),
        "the drop pushed to the owner from the old address, then the session end, then the wait (emu ek23)"
    );
    let rf = fn_body(&net, "asyncfnrf_gone_wait(chip:&mutChip,p2:&mutcrate::p2::P2,since:u64)->bool{");
    assert!(rf.contains("ifg7250_radio::mgmt::address_change_proceeds(since,now,gone){ifgone{returntrue;}"), "RF gone or t_reset_wait");
    assert!(rf.contains("crate::after_ms(1).await;p2.rf_off_pass(crate::now_ms());"), "the key path's pass runs the unkey sequence meanwhile");
    let p2 = board_code("app/src/p2.rs");
    let pass = fn_body(&p2, "pubfnrf_off_pass(&mutself,now:u64){");
    assert!(pass.contains("self.key.tick(") && pass.contains("self.key.poll_relays(") && pass.contains("crate::telemetry::limits_step("), "the unkey poll, the relays, the readings");
    assert!(!pass.contains("chip") && !pass.contains("send"), "it sends nothing");
    assert_eq!(net.matches("address_change(&mutchip,p2).await;").count(), 5, "Set IP, SET_CONFIG, the DHCP lease, DECLINE, the previous configuration");
    assert_eq!(net.matches("address_change(chip,p2).await;").count(), 1, "relink");
    let step = fn_body(&net, "fndhcp_step(");
    assert!(step.contains("*lease=Some(new);") && !step.contains("address_change"), "the DHCP step hands the new address over");
    assert!(net.contains("ifletSome(new)=lease{address_change(&mutchip,p2).await;let_=chip.set_ip(new.ip,new.mask,new.gateway);"), "the lease's address after the wait");
    assert!(net.contains("address_change(chip,p2).await;close_all(chip).await;"), "relink closes after the wait");
    assert!(net.contains("address_change(&mutchip,p2).await;close_all(&mutchip).await;"), "SET_CONFIG closes after the wait");
}

/// The DDC0 path counts every packet lost after a send took it, whoever read the loss (fw-m2's
/// T1 on a9384502): p2.rs feeds Ddc0::failed_sends only from Ch394::accepted_lost (failed
/// transfers and TIMEOUTs), and takes a send's Err(SendTimeout) as this packet sent. The board is
/// not host-tested, so the text is checked here.
#[test]
fn ddc0_counts_packets_lost_after_a_send_through_accepted_lost_only() {
    let p2 = std::fs::read_to_string(firmware_root().join("board/app/src/p2.rs")).unwrap();
    let calls: Vec<&str> = p2.lines().map(str::trim).filter(|l| l.contains("ddc0.failed_sends(")).collect();
    assert_eq!(calls.len(), 2, "the pass and the session end: {calls:?}");
    for c in &calls {
        assert_eq!(*c, "self.ddc0.failed_sends(chip.accepted_lost(S1035), chip.sends[S1035 as usize]);");
    }
    assert!(p2.contains("matches!(chip.udp_send_deferred(S1035, o.0, o.1, p), Ok(()) | Err(g7250_ch394::Error::SendTimeout))"));
}

/// Every Set IP store write starts its 60 s at the end of the write, rounded up to the ms
/// (netcfg::write_end_ms), so the next one comes a full 60 s after every part of it (B3.9 "at
/// most once per 60 s"; 0121; emu ek30 on 5a33f2a7, T-B3-36: 59.999416 s). The board is not
/// host-tested, so the text is checked here.
#[test]
fn every_set_ip_store_write_starts_its_60_s_at_its_end_rounded_up_b3_9_0121_emu_ek30() {
    let net = board_code("app/src/net.rs");
    assert_eq!(net.matches("set_ip_writes.wrote(").count(), 2, "the write at the Set IP and the deferred write");
    assert_eq!(net.matches("set_ip_writes.wrote(netcfg::write_end_ms(crate::now().as_micros()));").count(), 2);
}

/// The DDC0 slot's read bounds (0054 item 2, 0141 item 2; spec bca3978f; ddc::DDC0_PER_SLOT):
/// P2's DDC0 pass sends one packet at most, only from ddc0_slot, which P2::tick does not call;
/// net.rs runs the slot right after each tick only when the check before it (read_hp_drained:
/// 1027, and 1029 with 1027 after each) ended finding both sockets empty, whatever it read before
/// (emu's 0142 runs: a check that had to read nothing starved DDC0 under a DUC I&Q stream), and
/// checks again right after it; every
/// 1027 entry of the pass is such a check; the loop does not sleep while a DDC0 packet's worth
/// waits. radio tests/read_bounds.rs models this order at the 1 ms worst cases. The board loop is
/// not host-tested, so its order is checked here as text.
#[test]
fn the_ddc0_slot_runs_only_between_two_checks_of_1027_and_1029_the_first_empty_0054_0141() {
    let p2 = std::fs::read_to_string(firmware_root().join("board/app/src/p2.rs")).unwrap();
    assert_eq!(p2.matches("self.ddc0.pass_max(&mut board, &crate::rx::RING, &cal, want, rf_safe, max_packets, |p| {").count(), 1, "p2's one DDC0 pass, capped");
    assert_eq!(p2.matches("self.ddc0.pass(").count(), 0, "no uncapped DDC0 pass on the board");
    // The slot with its cap, and the keyed pause's drain from the tick with cap 0 (no send; 0142).
    assert_eq!(p2.matches("self.ddc0_pass(chip, 1);").count(), 1, "the slot's pass, one packet at a time");
    assert_eq!(p2.matches("self.ddc0_pass(chip, 0);").count(), 1, "the pause's drain");
    // The tick starts the keyed pause from the status, not only once a slot has seen it (emu's
    // prove run on 3e99a61f: keyed beside a DUC stream no slot came and the pause never started).
    assert!(p2.contains("if self.ddc0.paused() || g7250_radio::ddc::keyed_pause(self.regs.stream_status as u8) {\n            self.ddc0_pass(chip, 0);\n        }"));
    assert_eq!(p2.matches("self.ddc0_pass(").count(), 2);
    let p2_code = board_code("app/src/p2.rs");
    let slot = fn_body(&p2_code, "pubfnddc0_slot(&mutself,chip:&mutChip){");
    assert!(slot.starts_with("{crate::wakes::count(crate::wakes::Net::Slots,1);lett=crate::now();letpackets=self.ddc0_slot_packets(t.as_millis());foriin0..packets{ifi!=0{self.slot_tick(chip);}self.ddc0_pass(chip,1);let_=chip.complete();}letus=crate::since(t).as_micros();self.max_slot_us=self.max_slot_us.max(us);"), "one packet at a time, the safety tick between, each packet's data ended: {slot}");
    assert_eq!(fn_body(&p2_code, "fnslot_tick(&mutself,chip:&mutChip){"), "{ifself.safety_tick_due(crate::now().as_micros()){self.tick_key(chip,crate::now_ms());self.tick_limits(chip,crate::now_ms());}}");
    // The slot's cap: four beside a DUC stream while DDC0 is first and unkeyed (1027 within 10 ms;
    // spec 4358a9a0), else one (the 2 ms bounds; ddc.rs asserts both). The stream by 0143's rule
    // (ddc::DucStream, host-tested in radio tests/read_bounds.rs).
    let p2c = board_code("app/src/p2.rs");
    assert_eq!(
        fn_body(&p2c, "fnddc0_slot_packets(&mutself,now:u64)->usize{"),
        "{letstream=self.duc_stream_running(now);ifself.ddc0_first()&&!self.transmitting()&&stream{g7250_radio::ddc::DDC0_PER_SLOT_BESIDE_DUC}else{g7250_radio::ddc::DDC0_PER_SLOT}}"
    );
    // 0143 item 1: an arrival is the owner's datagram read (whole or its header) or one held in
    // 1029 at a check that leaves it unread; item 2: feeding the DUC as B10.7 item 3 says.
    assert_eq!(p2c.matches("self.duc_stream.read(").count(), 1, "the owner's datagram on 1029 only");
    assert_eq!(p2c.matches("self.duc_stream.held(").count(), 1, "a datagram held in 1029");
    assert_eq!(fn_body(&p2c, "fnduc_feeds(&self)->bool{"), "{self.duc_takes_iq()&&!(self.transmitting()&&!self.key.duc_iq_in_use_from_the_sequence())}");
    assert!(p2c.contains("if!old_owner&&let[a,b,c,d,..]=*p{self.gaps_1029.on(u32::from_be_bytes([a,b,c,d]));letfeeds=self.duc_feeds();self.duc_stream.read(from,Some(from),feeds,now);}"), "read on the owner's branch of duc_iq_cpu");
    let net = std::fs::read_to_string(firmware_root().join("board/app/src/net.rs")).unwrap();
    let lines: Vec<&str> = net.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with("//")).collect();
    let mut ticks = 0;
    for (i, l) in lines.iter().enumerate() {
        if l.starts_with("p2.tick(") {
            ticks += 1;
            let after = &lines[i + 1..i + 9];
            assert_eq!(after[0], "step(&mut steps, 0, t);");
            let gate = ["if read_hp_drained(&mut chip, p2, &mut rx, &mut held, &mut hp_rx, &mut steps).1 {", "p2.ddc0_slot(&mut chip);", "read_hp(&mut chip, p2, &mut rx, &mut held, &mut hp_rx, &mut steps);", "}"];
            let gate_handled = ["let (read, drained) = read_hp_drained(&mut chip, p2, &mut rx, &mut held, &mut hp_rx, &mut steps);", "handled |= read;", "if drained {", "p2.ddc0_slot(&mut chip);", "handled |= read_hp(&mut chip, p2, &mut rx, &mut held, &mut hp_rx, &mut steps);", "}"];
            assert!(after[1..5] == gate || after[1..7] == gate_handled, "net.rs: p2.tick without the gated DDC0 slot after it: {after:?}");
        }
    }
    assert_eq!(ticks, 2);
    assert_eq!(net.matches("p2.ddc0_slot(&mut chip);").count(), 2, "the two slots above");
    assert_eq!(net.matches("p2.ddc0_slot(").count(), 4, "and read_hp_drained's two: while DDC0 is first, and keyed in the DUC's slack (0145 (c))");
    assert!(net.contains("if sock == crate::p2::S1027 {\n                        handled |= read_hp(&mut chip, p2, &mut rx, &mut held, &mut hp_rx, &mut steps);\n                        continue;\n                    }"), "every 1027 entry of the pass is a whole check");
    // DDC0 first (0142 item 2): the pass's own 1029 entries step aside; 1029 only through read_hp.
    assert!(net.contains("if sock == crate::p2::S1029 && p2.ddc0_first() {\n                        continue;\n                    }"));
    assert_eq!(fn_body(&p2c, "pubfnddc0_first(&self)->bool{"), "{self.regs.stream_status asu8==g7250_radio::stream::RUNNING&&!self.keyed_beside_duc()}".replace(" ", ""));
    assert_eq!(fn_body(&p2c, "fnkeyed_beside_duc(&self)->bool{"), "{self.transmitting()&&self.key.duc_iq_in_use_from_the_sequence()}");
    assert_eq!(net.matches("if p2.ddc0_backlog() {").count(), 3, "both sleeps end at once while a DDC0 packet waits, and read_hp_drained's cap");
    assert_eq!(net.matches("} else if p2.ddc0_backlog() {").count(), 1, "read_hp_drained's: none of 1029 while a DDC0 packet waits (0142 item 2)");
}

/// The takeover entry of A2.4 (at most one per second per pair) goes to the log READ_LOG reads,
/// not only to the console (A1.7; ek35 on 7b918c61, T-A2-09: console only). The board is not
/// host-tested, so the text is checked here.
#[test]
fn the_takeover_entry_goes_to_the_read_log_log_as_well_as_the_console_a2_4_t_a2_09_emu_ek35() {
    let p2 = board_code("app/src/p2.rs");
    let log = fn_body(&p2, "fnlog_takeover(&mutself,new:Addr,now:u64){");
    assert!(log.contains("println!(") && log.contains("self.takeover_entries.push((old,new,skipped));"), "console and the entry queue");
    let net = board_code("app/src/net.rs");
    let notes = fn_body(&net, "fnp2_notes(p2:&mutcrate::p2::P2,server:&mutServer<g7250_board::logmem::Mem>){");
    assert!(notes.contains("for(old,new,skipped)inp2.take_takeover_entries(){server.log.push("), "net.rs writes each to the log");
    assert!(notes.contains("takenoverby"));
    assert!(net.contains("p2_notes(p2,server);"), "every pass");
}

/// The emulator keying build's CW element word (spec c8e72a5e, Annex P "Emulator keying build"):
/// stored only in emu_keys::element, behind the identity read, from the keyer timer's output
/// (cw_timer.rs, at the actual edge; spec's item (2)) and at the unkey before RF off (the timer's
/// force_off), and only in the emu-keys build. The board is not host-tested, so the text is
/// checked here.
#[test]
fn the_cw_element_word_is_stored_only_behind_the_identity_and_only_in_the_emu_keys_build_c8e72a5e() {
    let ek = board_code("app/src/emu_keys.rs");
    let el = fn_body(&ek, "pubfnelement(on:bool){");
    assert!(el.contains("ifletSome(w)=word&&g7250_safety::emu_keys::may_key(identity_word()){"), "behind the identity read");
    assert!(el.contains("core::ptr::write_volatile(g7250_safety::emu_keys::ELEMENT_ADDR"));
    assert_eq!(ek.matches("write_volatile(").count(), 1, "the one store of the build");
    let main = board_code("app/src/main.rs");
    assert!(main.contains("fncw_element(&mutself,_on:bool){}"), "the key path's mirror writes nothing");
    assert!(main.contains("fnunkey(&mutself){cw_timer::force_off();"), "before RF off");
    assert_eq!(main.matches("emu_keys::element(").count(), 0);
    let cwt = board_code("app/src/cw_timer.rs");
    assert_eq!(cwt.matches("emu_keys::element(").count(), 1, "the timer's output only");
    assert!(cwt.contains("fnoutput(on:bool){#[cfg(feature=\"emu-keys\")]crate::emu_keys::element(on);#[cfg(not(feature=\"emu-keys\"))]let_=on;}"));
    for f in ["app/src/net.rs", "app/src/p2.rs", "app/src/pa_dac.rs", "app/src/rx.rs"] {
        assert!(!board_code(f).contains("ELEMENT_ADDR"), "{f}");
    }
}

/// Keyed 48's (A) (openg7250's go): the CH394's short transfers go as one lean SPI6 transfer
/// (lean_in_place): bounded (gate's O1 on 220: its status reads count down from
/// ddc::lean_poll_bound and an overrun or mode fault ends it), and SPI6 left off with TSIZE back
/// to 0 on every way out, as embassy's own transfers expect; embassy's per-byte blocking transfer
/// is no longer used on SPI6.
#[test]
fn every_short_spi6_transfer_is_one_bounded_lean_transfer_a() {
    let net = board_code("app/src/net.rs");
    let lean = fn_body(&net, "fnlean_in_place(buf:&mut[u8])->Result<(),spi::Error>{");
    for part in [
        "SPI6.cr2().modify(|w|w.set_tsize(nasu16));",
        "SPI6.cr1().modify(|w|w.set_cstart(true));",
        "letmutpolls=g7250_radio::ddc::lean_poll_bound(n);",
        "ifsr.ovr()||sr.modf(){breakfalse;}",
        "ifgot==n&&sr.eot(){breaktrue;}",
        "ifsent<n&&sent-got<LEAN_AHEAD&&sr.txp(){",
        "polls-=1;ifpolls==0{breakfalse;}",
        "SPI6.cr1().modify(|w|w.set_spe(false));SPI6.cr2().modify(|w|w.set_tsize(0));ifok{",
    ] {
        assert!(lean.contains(part), "lean_in_place: {part}");
    }
    assert_eq!(lean.matches("loop{").count(), 1, "the one bounded loop");
    assert!(!net.contains("SpiBus::transfer_in_place(") && !net.contains("SpiBus::transfer("), "no per-byte embassy transfer on SPI6 (gate's N1 on 227: Operation::Transfer goes lean too)");
    let ch394 = code_of(&std::fs::read_to_string(firmware_root().join("crates/ch394/src/lib.rs")).unwrap());
    assert!(!ch394.contains("Operation::Transfer("), "the CH394 driver builds no Operation::Transfer");
    assert!(net.contains("iflean_len<=LEAN_MAX{"));
    // 0152 (a) S3: any transaction of LEAN_MAX bytes in all goes lean, whatever its operations'
    // lengths; a datagram whose header and data fit goes at once as one (the status packet).
    assert!(net.contains("letlean_len:usize=ops.iter().map(|op|matchop{Operation::Read(b)=>b.len(),Operation::TransferInPlace(b)=>b.len(),Operation::Write(b)=>b.len(),_=>LEAN_MAX+1,}).fold(0,|a,l|a.saturating_add(l));"), "the lean rule by the total");
    assert!(net.contains("ifhead.len()+data.len()<=LEAN_MAX||data.len()<DMA_MIN||data.len()>DMA_BUF{returnself.transaction("), "a short datagram at once");
    assert_eq!(net.matches("lean_in_place(h)").count(), 2, "the kept transfers' headers");
    assert!(net.contains("+LEAN_STUCK.load(core::sync::atomic::Ordering::Relaxed)asu64;"), "counted in spi_dma_stuck");
}

/// A3.6 "Stall while keyed" (0147 (b); gate's KH1, option (4) and its conditions on 227):
/// - the stamps are atomics only, written by the net task after each High Priority packet the
///   key path acted on, after each tick_key, and at the end of each limits' safety tick;
/// - the TX path task's tick checks them first; when stalled it sets the mark, puts PB14 low and
///   stops without the pins (stop_keyed_stall), and nothing else: no FPGA, SPI or relay;
/// - the PA DAC latches no word after the mark: the check and the LD pulse in one critical
///   section (gate's N2 on 226);
/// - the start raises INTERNAL_ERROR keyed-stall for the backstop's stop.
#[test]
fn the_keyed_stall_backstop_uses_atomic_stamps_and_only_pb14_and_the_stop_0147() {
    let bs = board_code("app/src/backstop.rs");
    assert!(!bs.contains("Mutex") && !bs.contains("RefCell") && !bs.contains(".lock("), "atomics only");
    // Gate's condition on 232: the backstop's own clock, stepped only in its interrupt; never
    // embassy's (now(), Instant) anywhere in the backstop.
    assert!(!bs.contains("crate::now") && !bs.contains("Instant") && !bs.contains("embassy_time"), "no embassy clock in the backstop");
    assert_eq!(bs.matches("COUNTER.store(").count(), 1, "the counter stepped in one place");
    let tick = fn_body(&bs, "pubfnon_tick(){");
    assert_eq!(
        tick,
        "{embassy_stm32::pac::TIM6.sr().write(|w|w.set_uif(false));letnow=COUNTER.load(Relaxed).wrapping_add(1);COUNTER.store(now,Relaxed);ifg7250_safety::backstop::stalled(now,KEYED.load(Relaxed),HP.load(Relaxed),TICK.load(Relaxed),TIMEOUT_MS.load(Relaxed)).is_some(){STALLED.store(true,Relaxed);g7250_board::safe::bias_safe_now();g7250_board::stop::stop_keyed_stall();}}",
        "bounded: the flag, the step, atomic reads, the compare; on a trip only the mark, PB14 and the stop"
    );
    for bad in ["fpga", "spi", "pa_dac", "keyseq::key", "unkey", "reassert", "apply_at_reset", "chain_a", "rx::", "net::", "loop{", "while"] {
        assert!(!bs.contains(bad), "backstop.rs names {bad}");
    }
    let p2 = board_code("app/src/p2.rs");
    assert_eq!(p2.matches("crate::backstop::stamp_key(self.key.last_hp_ms(),self.key.keyed_or_keying(),self.regs.keyed_timeout_ms);").count(), 3, "after each acted packet, each tick_key and each rf_off_pass's tick, keyed from the key sequence's first step (N1)");
    assert_eq!(p2.matches("crate::backstop::stamp_tick();").count(), 2, "the limits' tick, in the normal pass and in rf_off_pass");
    // The RF-gone wait's pass stamps both, after its tick and after its limits step (KH1: without
    // them a SET_CONFIG or an address change while armed tripped keyed-stall 19 ms into the wait).
    let rfo = fn_body(&p2, "pubfnrf_off_pass(&mutself,now:u64){");
    let tick = rfo.find("let_=self.key.tick(").expect("the key path's tick");
    let sk = rfo.find("crate::backstop::stamp_key(").expect("stamp_key in rf_off_pass");
    let lim = rfo.find("crate::telemetry::limits_step(").expect("the limits step");
    let st = rfo.find("crate::backstop::stamp_tick();").expect("stamp_tick in rf_off_pass");
    assert!(tick < sk && sk < lim && lim < st, "stamp_key after the tick, stamp_tick after the limits step");
    let net = board_code("app/src/net.rs");
    assert_eq!(fn_body(&net, "asyncfnrf_gone_wait(").matches("p2.rf_off_pass(crate::now_ms());").count(), 2, "the wait steps rf_off_pass every ms");
    let main = board_code("app/src/main.rs");
    // The interrupt: TIM6, its handler the backstop's tick alone; tx_path no longer checks.
    assert!(main.contains("fnTIM6_DAC(){backstop::on_tick();}"));
    assert!(!fn_body(&main, "asyncfntx_path(){").contains("backstop::"), "tx_path no longer runs the backstop");
    // The priorities (gate's review 232): the backstop alone at 0; EXTI15_10, the time driver
    // and the BDMA at 1; the safety executor at 6; checked once after start.
    assert!(main.contains("embassy_stm32::interrupt::EXTI15_10.set_priority(Priority::P1);embassy_stm32::interrupt::TIM8_BRK_TIM12.set_priority(Priority::P1);embassy_stm32::interrupt::CEC.set_priority(Priority::P6);"));
    assert!(main.contains("c.bdma_interrupt_priority=embassy_stm32::interrupt::Priority::P1;"));
    assert!(bs.contains("embassy_stm32::interrupt::TIM6_DAC.set_priority(embassy_stm32::interrupt::Priority::P0);"));
    let mut p0 = 0;
    for (f, code) in code_lines() {
        if f.to_string_lossy().contains("vendor") {
            continue;
        }
        if code.contains("Priority::P0") {
            p0 += 1;
            assert!(f.ends_with("board/app/src/backstop.rs"), "{}: only the backstop's timer at priority 0", f.display());
        }
    }
    assert_eq!(p0, 1);
    // At every roll from the second on (gate's 232 N1), reported once.
    assert!(main.contains("ifn>=2{irq_priorities_check();}"));
    assert!(main.contains("ifon&(1<<b)!=0&&nvic.ipr[n].read()!=g7250_safety::backstop::irq_priority_byte(n==tim6,n==tim7,n==cec)&&!SEEN.swap(true,core::sync::atomic::Ordering::Relaxed){"));
    assert_eq!(main.matches("irq_priorities_check();").count(), 1);
    assert!(main.contains("ifhandover.is_some_and(|h|h.unexpected_stop)&&stopped_keyed_stall(){fault::raise_internal(g7250_safety::fault::internal::KEYED_STALL);}elseifflags.wdt_reset_at_start("));
    // N2: the PA DAC's LD section under interrupt::free (PRIMASK, which masks priority 0 too).
    let dac = board_code("app/src/pa_dac.rs");
    assert!(dac.contains("letlatched=cortex_m::interrupt::free(|_|{ifcrate::backstop::stalled(){returnfalse;}d.ld.set_high();cortex_m::asm::delay(LD_CYCLES);d.ld.set_low();true});"), "no LD after the mark (N2)");
    assert!(!dac.contains("basepri"), "PRIMASK, not BASEPRI");
    assert_eq!(dac.matches("d.ld.set_high()").count(), 1, "the one LD pulse");
    let safe = board_code("common/src/safe.rs");
    assert_eq!(fn_body(&safe, "pubfnbias_safe_now(){"), "{for(port,pin,high)ing7250_safety::keyseq::bias_safe_writes(){drive(port,pin,high);}}", "PB14 only");
    for (f, code) in code_lines() {
        if code.contains("stop_keyed_stall()") && !f.ends_with("board/common/src/stop.rs") {
            assert!(f.ends_with("board/app/src/backstop.rs"), "{}: only the backstop stops keyed-stall", f.display());
        }
    }
}

/// DL1 (spec ba97dbad, A3.10): two counts in 1 ms slices of the backstop's counter (TIM6), never
/// on embassy's clock: the service's timed on TIM6's counter, the vector's on the DWT cycle
/// counter (the DWT step); past either an edge is shed (its pending bit cleared,
/// no serve) and counted. The service's: DRDY_BUDGET_US from DrdyHandler's admit to the end of
/// its serves (TIM6 read after the admit), a new slice from 0, as 0149 (a1) counts it and as on 987f7d80 (emu's T-B10-56 and
/// -57 on e7793681: with the whole vector against it, 25.2 % lost at 192 kS/s against 13.6 %).
/// The whole vector's: DRDY_VECTOR_CAP_US, every entry's, shed ones included, ExtiEnter's TIM6
/// time to ExtiLeave's, carried over slices (emu's T-B6-09 on 987f7d80: with only the service
/// counted, the vector took every cycle at 48 kHz and DL1 never shed).
#[test]
fn the_drdy_vector_keeps_to_its_budget_per_millisecond_counted_from_exti_enter_to_exti_leave_dl1() {
    let rx = board_code("app/src/rx.rs");
    let h = fn_body(&rx, "unsafefndrdy_entry(permit:&g7250_safety::fpga_gate::BusPermit){");
    let admit = h.find("letkept=DL1_SLICE.load(Ordering::Relaxed);let(serve_ok,slice,svc,busy)=g7250_safety::fpga_gate::drdy_admit(crate::backstop::counter(),kept,DL1_SVC_US.load(Ordering::Relaxed),DL1_BUSY_US.load(Ordering::Relaxed));ifslice!=kept{DL1_SLICE.store(slice,Ordering::Relaxed);DL1_SVC_US.store(svc,Ordering::Relaxed);DL1_BUSY_US.store(busy,Ordering::Relaxed);}").expect("the service's start, the admit, the slice and both times kept");
    let shed = h.find("if!serve_ok{ifbus.drdy_pending(){bus.drdy_clear_pending();crate::wakes::drdy_shed();letblocks=WATCH.shed();ifblocks!=0{unsafe{RING.push_lost(blocks.saturating_mul(nasu32))};}}return;}").expect("the shed path: the pending bit cleared, the shed counted, its block lost now (rx_lost; ddc::DrdyWatch::shed so the next service does not count it again)");
    let lp = h.find("return;}lett0=crate::backstop::tim6_us();forkin0..g7250_safety::fpga_gate::DRDY_SERVES_PER_ENTRY{let(serve,clear)=g7250_safety::fpga_gate::drdy_first(bus.drdy_pending(),n!=0);ifk!=0&&serve&&!g7250_safety::fpga_gate::drdy_serve_again(busy,dl1_entry_us()){break;}ifclear{").expect("the service's start after the shed path, the services, a second block only within the cap, judged when a second edge is there (the cheaper vector: no TIM6 read without one)");
    let svc_end = h.find("DL1_SVC_US.store(svc.wrapping_add(g7250_safety::fpga_gate::drdy_spent_us(t0,crate::backstop::tim6_us())),Ordering::Relaxed);}").expect("the service's time at the serves' end");
    assert!(admit < shed && shed < lp && lp < svc_end, "admit, shed, the service's start and serves, then its time");
    assert!(h.ends_with("DL1_SVC_US.store(svc.wrapping_add(g7250_safety::fpga_gate::drdy_spent_us(t0,crate::backstop::tim6_us())),Ordering::Relaxed);}"), "the service's time is the handler's last act");
    assert_eq!((h.matches("tim6_us()").count(), h.matches("drdy_spent_us").count()), (2, 1), "the service's two TIM6 reads, nothing else timed in DrdyHandler");
    assert_eq!(fn_body(&rx, "fndl1_entry_us()->u32{"), "{dl1_cycles_us(g7250_board::flash::cycles_now().wrapping_sub(crate::wakes::exti_enter_cycles()))}", "the entry's time on the cycle counter from ExtiEnter's read, wrapping");
    // The DWT step: the vector's time in DWT cycles over the clock tree's cycles a us (a 0-cycle
    // span, the counter stopped, as the cap: fpga_gate::drdy_cycles_us, host-tested), flagged
    // once and logged by the net task.
    assert_eq!(fn_body(&rx, "fndl1_cycles_us(cycles:u32)->u32{"), "{ifcycles==0{DL1_CLOCK_STOPPED.store(true,Ordering::Relaxed);}g7250_safety::fpga_gate::drdy_cycles_us(cycles,DL1_CYCLES_PER_US)}");
    assert!(rx.contains("constDL1_CYCLES_PER_US:u32=g7250_board::console::CORE_HZ/1_000_000;const_:()=assert!(DL1_CYCLES_PER_US*1_000_000==g7250_board::console::CORE_HZ&&DL1_CYCLES_PER_US!=0);"), "the unit from the clock tree's constant, checked at compile time");
    assert_eq!(fn_body(&rx, "pubfndl1_report(){"), "{ifDL1_CLOCK_STOPPED.load(Ordering::Relaxed){DL1_BUSY_US.store(u32::MAX,Ordering::Relaxed);crate::fault::raise_internal(g7250_safety::fault::internal::DL1_CYCLE_COUNTER);}}", "a stopped time base: INTERNAL_ERROR dl1-cycle-counter (latched, once) and the bucket held full until a reset (spec 9686ae02, A3.10)");
    assert!(!rx.contains("DL1_CLOCK_STOPPED.store(false"), "the stop latched until a reset");
    // No code stops CYCCNT: DWT_CTRL and DEMCR written only by flash::cycle_counter_on (a debug
    // probe writing them stops DDC0 by design, spec 9686ae02).
    for (f, code) in code_lines() {
        if code.contains("DWT_CTRLas*mut") || code.contains("DEMCRas*mut") {
            assert!(f.ends_with("board/common/src/flash.rs"), "{}: only cycle_counter_on writes DWT_CTRL or DEMCR: {code}", f.display());
        }
    }
    assert!(board_code("app/src/main.rs").contains("wakes::roll();rx::dl1_report();"), "looked at once a second, after the roll");
    // The service's time from 0 in each slice; the vector's carried over slices, less the cap for
    // each (a leaky bucket), at the admit and the leave alike; serve while both are under theirs.
    let gate = std::fs::read_to_string(firmware_root().join("crates/safety/src/fpga_gate.rs")).unwrap();
    let gate = code_of(&gate);
    assert_eq!(fn_body(&gate, "pubconstfndrdy_admit(slice_now:u32,slice_kept:u32,svc_us:u32,busy_us:u32)->(bool,u32,u32,u32){"), "{letsvc=drdy_svc(slice_now,slice_kept,svc_us);letbusy=drdy_carry(slice_now,slice_kept,busy_us);(svc<DRDY_BUDGET_US&&busy<DRDY_VECTOR_CAP_US,slice_now,svc,busy)}");
    assert!(fn_body(&gate, "pubconstfndrdy_leave(slice_now:u32,slice_kept:u32,svc_us:u32,busy_us:u32,spent_us:u32)->(u32,u32,u32){").starts_with("{letsvc=drdy_svc(slice_now,slice_kept,svc_us);letbusy=drdy_carry(slice_now,slice_kept,busy_us);"));
    assert_eq!(fn_body(&gate, "pubconstfndrdy_svc(slice_now:u32,slice_kept:u32,svc_us:u32)->u32{"), "{ifslice_now!=slice_kept{0}else{svc_us}}");
    assert!(fn_body(&gate, "pubconstfndrdy_carry(slice_now:u32,slice_kept:u32,busy_us:u32)->u32{").contains("gone.saturating_mul(DRDY_VECTOR_CAP_US)"));
    assert_eq!(fn_body(&gate, "pubconstfndrdy_serve_again(busy_us:u32,entry_us:u32)->bool{"), "{busy_us.saturating_add(entry_us)<DRDY_VECTOR_CAP_US}");
    assert!(gate.contains("pubconstDRDY_BUDGET_US:u32=500;") && gate.contains("pubconstDRDY_VECTOR_CAP_US:u32=750;"));
    assert!(!h.contains("Instant") && !h.contains("crate::now"), "the budget on TIM6 and the backstop's counter only");
    assert!(!rx.contains("fndl1_enter(") && !rx.contains("DL1_T0"), "no TIM6 time of the vector's own: its span is on the cycle counter, the slices alone on TIM6's 1 ms");
    assert_eq!(fn_body(&rx, "pubfndl1_leave(cycles:u32){"), "{letkept=DL1_SLICE.load(Ordering::Relaxed);let(slice,svc,busy)=g7250_safety::fpga_gate::drdy_leave(crate::backstop::counter(),kept,DL1_SVC_US.load(Ordering::Relaxed),DL1_BUSY_US.load(Ordering::Relaxed),dl1_cycles_us(cycles));ifslice!=kept{DL1_SLICE.store(slice,Ordering::Relaxed);DL1_SVC_US.store(svc,Ordering::Relaxed);}DL1_BUSY_US.store(busy,Ordering::Relaxed);}", "the slice from the backstop's counter at the leave; the entry's time from ExtiLeave's cycles");
    assert_eq!((rx.matches("DL1_BUSY_US.store(").count(), rx.matches("DL1_SVC_US.store(").count(), rx.matches("DL1_SLICE.store(").count()), (3, 3, 2), "the admit, the leave and the latched stop store the bucket");
    assert_eq!(rx.matches("DL1_CLOCK_STOPPED.store(").count(), 1);
    // ExtiEnter and ExtiLeave: the vector's first and last handlers, each calling its end once.
    let net = board_code("app/src/net.rs");
    assert!(net.contains("EXTI15_10=>crate::wakes::ExtiEnter,crate::rx::DrdyHandler,Ch394IntHandler,crate::wakes::ExtiLeave;"), "the vector's handler order");
    let w = board_code("app/src/wakes.rs");
    let enter = w.find("implembassy_stm32::interrupt::typelevel::Handler<embassy_stm32::interrupt::typelevel::EXTI15_10>forExtiEnter{").expect("ExtiEnter");
    let leave = w.find("implembassy_stm32::interrupt::typelevel::Handler<embassy_stm32::interrupt::typelevel::EXTI15_10>forExtiLeave{").expect("ExtiLeave");
    let e = fn_body(&w[enter..], "unsafefnon_interrupt(){");
    let l = fn_body(&w[leave..], "unsafefnon_interrupt(){");
    assert!(e.ends_with("EXTI_ENTER.store(g7250_board::flash::cycles_now(),Relaxed);}"), "ExtiEnter's cycle read, the vector's start for the load line and DL1: {e}");
    assert!(l.starts_with("{letc=g7250_board::flash::cycles_now().wrapping_sub(EXTI_ENTER.load(Relaxed));") && l.ends_with("crate::rx::dl1_leave(c);}"), "ExtiLeave's cycles, the same span to the load line and to DL1: {l}");
    assert_eq!((w.matches("EXTI_ENTER.store(").count(), w.matches("crate::rx::dl1_leave(").count()), (1, 1));
}

/// A3.6 (spec ba97dbad; gate's item 8 on 987f7d80's T-B6-09): the backstop's TIM6_DAC is the only
/// vector at priority 0, and EXTI15_10 (DRDY and the CH394 INT#) is at 1 or lower, so the
/// backstop preempts a DRDY storm while keyed. Every set_priority of the board's own code names its
/// vector; none but TIM6_DAC gets P0.
#[test]
fn tim6_dac_alone_is_at_priority_0_and_exti15_10_at_1_or_lower_so_the_backstop_preempts_drdy() {
    let mut p0 = std::vec::Vec::new();
    let mut exti = std::vec::Vec::new();
    for (f, code) in code_lines() {
        if f.to_string_lossy().contains("vendor") {
            continue;
        }
        for part in code.split(".set_priority(").skip(1) {
            let prio = part.split(')').next().unwrap_or("");
            if prio.ends_with("Priority::P0") {
                p0.push(f.display().to_string());
            }
        }
        for part in code.split("EXTI15_10.set_priority(").skip(1) {
            exti.push(part.split(')').next().unwrap_or("").to_string());
        }
        // No other way to a priority byte in the board's code.
        assert!(!code.contains("set_priority_with_cs(") || f.to_string_lossy().contains("vendor"), "{}", f.display());
    }
    assert_eq!(p0.len(), 1, "one P0 set_priority: {p0:?}");
    assert!(p0[0].ends_with("board/app/src/backstop.rs"), "{p0:?}");
    let bs = board_code("app/src/backstop.rs");
    assert_eq!(bs.matches(".set_priority(").count(), 1);
    assert!(bs.contains("embassy_stm32::interrupt::TIM6_DAC.set_priority(embassy_stm32::interrupt::Priority::P0);"));
    assert_eq!(exti.len(), 1, "EXTI15_10 given its priority once: {exti:?}");
    assert!(exti[0].ends_with("Priority::P1") || ["P2", "P3", "P4", "P5", "P6", "P7", "P8", "P9", "P10", "P11", "P12", "P13", "P14", "P15"].iter().any(|p| exti[0].ends_with(&format!("Priority::{p}"))), "EXTI15_10 at 1 or lower: {exti:?}");
}

/// A3.6's interrupt layout against the vendored HAL (spec ba97dbad; emu 1b206b80: EXTI0, enabled by
/// embassy's exti::init and never given a priority, read back at byte 0 and raised INTERNAL_ERROR
/// irq-priority): every EXTI vector the HAL's init enables on this chip is masked at start, before
/// interrupts are enabled, or given its layout priority. A HAL update that adds an EXTI vector name
/// fails here until it is classified.
#[test]
fn every_exti_vector_the_hal_enables_is_masked_or_has_its_layout_priority() {
    let exti = std::fs::read_to_string(firmware_root().join("board/vendor/embassy-stm32-0.6.0/src/exti/mod.rs")).unwrap();
    let exti_code = code_of(&exti);
    assert!(fn_body(&exti_code, "pub(crate)unsafefninit(_cs:critical_section::CriticalSection){").contains("foreach_exti_irq!(enable_irq);"), "init enables every EXTI vector");
    let lib = code_of(&std::fs::read_to_string(firmware_root().join("board/vendor/embassy-stm32-0.6.0/src/lib.rs")).unwrap());
    assert!(lib.contains("exti::init(cs);"), "embassy_stm32::init runs it");
    // The macro's arms: each `(NAME) => { $action!(NAME); };`.
    let m = exti_code.find("macro_rules!foreach_exti_irq{").expect("the macro");
    let body = block_at(&exti_code, m);
    let names: Vec<&str> = body.split("=>{$action!(").skip(1).filter_map(|s| s.split(')').next()).collect();
    // The STM32H725 (stm32-metapac 21.0.0, stm32h725ig: EXTI0-EXTI4 = 6-10, EXTI9_5 = 23,
    // EXTI15_10 = 40) has these; foreach_interrupt! expands no arm for a vector the chip lacks.
    const ON_CHIP: [&str; 7] = ["EXTI0", "EXTI1", "EXTI2", "EXTI3", "EXTI4", "EXTI9_5", "EXTI15_10"];
    const NOT_ON_CHIP: [&str; 18] = ["EXTI5", "EXTI6", "EXTI7", "EXTI8", "EXTI9", "EXTI10", "EXTI11", "EXTI12", "EXTI13", "EXTI14", "EXTI15", "EXTI0_1", "EXTI15_4", "EXTI1_0", "EXTI2_3", "EXTI2_TSC", "EXTI3_2", "EXTI4_15"];
    for n in &names {
        assert!(ON_CHIP.contains(n) || NOT_ON_CHIP.contains(n), "the HAL enables EXTI vector {n}: classify it (masked or its layout priority)");
    }
    for n in ON_CHIP {
        assert!(names.contains(&n), "{n} no longer in the HAL's list: check this test");
    }
    let main = board_code("app/src/main.rs");
    let init = main.find("letp=embassy_stm32::init(clock_config());").expect("the HAL's init");
    let mask = main.find("unsafe{(*cortex_m::peripheral::NVIC::PTR).icer[0].write(UNUSED_EXTI)};").expect("the unused EXTI vectors masked");
    let list = fn_body(&main, "constUNUSED_EXTI:u32=");
    let enable = main.find("unsafe{cortex_m::interrupt::enable()};").expect("interrupts enabled");
    let p1 = main.find("embassy_stm32::interrupt::EXTI15_10.set_priority(Priority::P1);").expect("EXTI15_10 at its layout priority");
    assert!(init < mask && mask < enable && mask < p1, "masked right after the HAL's init, before interrupts are enabled");
    // Every on-chip vector but the board's EXTI15_10 is in the masked list, and only those.
    assert!(list.contains("assert!(v[i]<32);m|=1<<v[i];"), "each below 32, one ICER0 bit each");
    assert_eq!(main.matches("icer[0].write(UNUSED_EXTI)").count(), 1);
    for n in ON_CHIP {
        let named = list.contains(&format!("embassy_stm32::interrupt::{n}asu32,"));
        assert_eq!(named, n != "EXTI15_10", "{n}");
    }
}

/// A3.6's layout against the vendored HAL's DMA init (spec ba97dbad; emu's 6d5b7890 runs:
/// interrupt 11, DMA1_STREAM0, at byte 0): dma_bdma.rs init sets every DMA vector it enables to one
/// of Config's DMA priorities. Each such priority it uses must be a Config field the board sets to
/// the layout's P1, and each Config `*_interrupt_priority` field the chip has, too. A HAL update
/// with a new field or priority fails here until it is classified. The board's own priorities are
/// set before interrupts are enabled.
#[test]
fn every_dma_vector_the_hal_enables_gets_the_layout_priority_from_config() {
    let root = firmware_root().join("board/vendor/embassy-stm32-0.6.0/src");
    let dma = code_of(&std::fs::read_to_string(root.join("dma/dma_bdma.rs")).unwrap());
    let init = fn_body(&dma, "pub(crate)unsafefninit(");
    // The priorities the init's arms use, each `set_priority_with_cs(cs, NAME)` before `enable()`.
    let used: Vec<&str> = init.split("set_priority_with_cs(cs,").skip(1).filter_map(|s| s.split(')').next()).collect();
    assert!(!used.is_empty() && init.matches("::enable();").count() == used.len(), "each enable after its priority: {used:?}");
    let lib = code_of(&std::fs::read_to_string(root.join("lib.rs")).unwrap());
    // Config's fields: `pub NAME_interrupt_priority: Priority`. The H725 has BDMA, DMA and MDMA
    // (stm32-metapac 21.0.0, stm32h725ig); GPDMA is not on this chip (its field is cfg'd out).
    let fields: Vec<&str> = lib.split("pub").filter_map(|s| s.split(":Priority,").next().filter(|f| f.ends_with("_interrupt_priority") && !f.contains(' ') && !f.contains('{'))).collect();
    const ON_CHIP: [&str; 3] = ["bdma", "dma", "mdma"];
    const NOT_ON_CHIP: [&str; 1] = ["gpdma"];
    for f in &fields {
        let fam = f.trim_end_matches("_interrupt_priority");
        assert!(ON_CHIP.contains(&fam) || NOT_ON_CHIP.contains(&fam), "the HAL's Config has {f}: classify it");
    }
    for u in &used {
        let fam = u.trim_end_matches("_priority");
        assert!(ON_CHIP.contains(&fam) || NOT_ON_CHIP.contains(&fam), "the HAL's DMA init uses {u}: classify it");
    }
    let main = board_code("app/src/main.rs");
    let cfg = fn_body(&main, "fnclock_config()->embassy_stm32::Config{");
    for fam in ON_CHIP {
        assert!(fields.iter().any(|f| *f == format!("{fam}_interrupt_priority")), "{fam}: no Config field any more");
        assert!(cfg.contains(&format!("c.{fam}_interrupt_priority=embassy_stm32::interrupt::Priority::P1;")), "{fam}_interrupt_priority at the layout's P1");
    }
    // The board's own priorities before interrupts are enabled.
    let p1 = main.find("embassy_stm32::interrupt::EXTI15_10.set_priority(Priority::P1);embassy_stm32::interrupt::TIM8_BRK_TIM12.set_priority(Priority::P1);embassy_stm32::interrupt::CEC.set_priority(Priority::P6);").expect("the board's priorities");
    let enable = main.find("unsafe{cortex_m::interrupt::enable()};").expect("interrupts enabled");
    assert!(p1 < enable, "the priorities are set before interrupts are enabled");
    assert_eq!(main.matches("cortex_m::interrupt::enable()").count(), 1);
}

/// A3.6's layout against every interrupt the vendored HAL can enable (gate on f16a77fc): each
/// vendored file with an NVIC call (an interrupt's enable(), unpend(), set_priority or
/// NVIC::unmask) is either reached by the firmware and covered against the layout, or belongs to
/// a driver the board never names. The board names only the embassy_stm32 modules listed here.
/// A new file, module or call fails the build until it is classified.
#[test]
fn every_interrupt_the_vendored_hal_can_enable_is_covered_or_never_reached() {
    let src = firmware_root().join("board/vendor/embassy-stm32-0.6.0/src");
    let mut files_v = Vec::new();
    files(&src, &mut files_v);
    let mut sites: Vec<String> = Vec::new();
    for f in files_v.iter().filter(|f| f.extension().is_some_and(|e| e == "rs")) {
        let rel = f.strip_prefix(&src).unwrap().to_string_lossy().replace('\\', "/");
        let text = std::fs::read_to_string(f).unwrap();
        let nvic = text.lines().any(|l| {
            let c = l.split("//").next().unwrap();
            let lc = c.to_ascii_lowercase();
            c.contains("unpend()") || c.contains("NVIC::unmask") || c.contains("set_priority") || (c.contains("enable()") && (lc.contains("interrupt") || lc.contains("irq")))
        });
        if nvic {
            sites.push(rel);
        }
    }
    // Reached by the firmware, each covered against the layout:
    // - exti/mod.rs: embassy_stm32::init's exti::init (every_exti_vector_the_hal_enables_...);
    // - dma/dma_bdma.rs: its dma::init (every_dma_vector_the_hal_enables_..., Config's P1);
    // - time_driver/gp16.rs: the time driver's TIM12 enable, no priority; TIM8_BRK_TIM12 at P1
    //   before interrupts are enabled (below).
    const REACHED: [&str; 3] = ["exti/mod.rs", "dma/dma_bdma.rs", "time_driver/gp16.rs"];
    // Never reached: the driver's module is not one the board names (BOARD_MODULES), or (marked)
    // not compiled for this board.
    const NOT_REACHED: [(&str, &str); 36] = [
        ("adc/f1.rs", "adc"), ("adc/f3.rs", "adc"), ("adc/f3_v1_1.rs", "adc"), ("adc/v1.rs", "adc"),
        ("aes/mod.rs", "aes"), ("can/bxcan/mod.rs", "can"), ("can/fdcan.rs", "can"), ("comp.rs", "comp"),
        ("cryp/mod.rs", "cryp"), ("dcmi.rs", "dcmi"), ("dts/mod.rs", "dts"), ("eth/v1/mod.rs", "eth"),
        ("eth/v2/mod.rs", "eth"), ("flash/asynch.rs", "flash"), ("hash/mod.rs", "hash"), ("i2c/mod.rs", "i2c"),
        ("ipcc.rs", "ipcc"), ("ltdc.rs", "ltdc"), ("pka/mod.rs", "pka"), ("qspi/mod.rs", "qspi"),
        ("rng.rs", "rng"), ("rtc/low_power.rs", "rtc"), ("saes/mod.rs", "saes"), ("sdmmc/mod.rs", "sdmmc"),
        ("spdifrx/mod.rs", "spdifrx"), ("timer/input_capture.rs", "timer"), ("timer/one_pulse.rs", "timer"),
        ("timer/pwm_input.rs", "timer"), ("tsc/tsc.rs", "tsc"), ("ucpd.rs", "ucpd"), ("usart/buffered.rs", "usart"),
        ("usart/mod.rs", "usart"), ("usb/mod.rs", "usb"), ("executor.rs", "executor"),
        // Compiled out for this board: GPDMA is not on the H725 (cfg gpdma), and the LPTIM time
        // driver is not the one time-driver-any takes here (the board's TIM12, below).
        ("dma/gpdma/mod.rs", "-gpdma"), ("time_driver/lptim.rs", "-lptim"),
    ];
    // The modules, and two crate-root types (Peri, Config) that enable nothing.
    const BOARD_MODULES: [&str; 15] = ["interrupt", "pac", "peripherals", "spi", "g7250", "time", "mode", "init", "gpio", "dma", "bind_interrupts", "wdg", "rcc", "Peri", "Config"];
    for s in &sites {
        let known = REACHED.contains(&s.as_str()) || NOT_REACHED.iter().any(|(f, _)| f == s);
        assert!(known, "vendored {s} can enable an interrupt: classify it (reached and covered, or never reached)");
    }
    for (f, m) in NOT_REACHED {
        assert!(!BOARD_MODULES.contains(&m), "{f}: its module {m} is one the board names");
    }
    for f in REACHED {
        assert!(sites.iter().any(|s| s == f), "{f} no longer enables an interrupt: check this test");
    }
    // The board names only BOARD_MODULES of embassy_stm32, by path (no `use embassy_stm32::{..}`
    // group hides one).
    for (f, code) in code_lines() {
        let path = f.to_string_lossy();
        if path.contains("/vendor/") || !path.contains("/board/") {
            continue;
        }
        assert!(!code.contains("embassy_stm32::{"), "{}: a grouped import from embassy_stm32 hides its modules: {code}", f.display());
        for part in code.split("embassy_stm32::").skip(1) {
            let m: String = part.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '!').collect();
            let m = m.trim_end_matches('!');
            assert!(BOARD_MODULES.contains(&m), "{}: names embassy_stm32::{m}: classify its interrupts first: {code}", f.display());
        }
    }
    // The time driver: embassy's TIM12 (time-driver-any on the H725) at P1 before interrupts are
    // enabled; the safety executor (embassy_executor's InterruptExecutor, which unmasks its vector
    // at start) on CEC at P6 before its start; the board's own enables, TIM6 and TIM7, each after
    // its priority.
    let cargo = std::fs::read_to_string(firmware_root().join("Cargo.toml")).unwrap();
    assert!(cargo.contains("embassy-stm32 = { version = \"0.6.0\", features = [\"stm32h725ig\", \"time-driver-any\""), "the time driver as classified");
    let main = board_code("app/src/main.rs");
    let tim12 = main.find("embassy_stm32::interrupt::TIM8_BRK_TIM12.set_priority(Priority::P1);").expect("TIM12's vector at P1");
    let cec = main.find("embassy_stm32::interrupt::CEC.set_priority(Priority::P6);").expect("CEC at P6");
    let enable = main.find("unsafe{cortex_m::interrupt::enable()};").expect("interrupts enabled");
    let start = main.find("SAFETY_EXECUTOR.start(embassy_stm32::interrupt::CEC)").expect("the safety executor's start");
    assert!(tim12 < enable && cec < start, "TIM12 before interrupts are enabled; CEC's priority before the executor unmasks it");
    let mut own = 0;
    for (f, code) in code_lines() {
        let path = f.to_string_lossy();
        if path.contains("/vendor/") || !path.contains("/board/") {
            continue;
        }
        let squeezed: String = code.split_whitespace().collect();
        if squeezed.contains(".enable()") && squeezed.contains("interrupt::") {
            own += 1;
            assert!(path.ends_with("board/app/src/backstop.rs") || path.ends_with("board/app/src/cw_timer.rs"), "{}: an interrupt enabled outside the backstop's TIM6 and the keyer's TIM7: {code}", f.display());
        }
    }
    assert_eq!(own, 2, "TIM6 and TIM7, each after its set_priority (pinned with the backstop and the keyer)");
}

/// The measurement folder carries the emulator's merged boot-plus-slot-A ELF (openg7250, 23 Dec; the
/// runner loads merged-<variant>.elf): made from the folder's own boot stage and app-a ELF with the
/// image tool, after SHA256SUMS, which stays as it was (the same seven files), and listed with every
/// file in EMU-SHA256SUMS, in the emulator folders' order.
#[test]
fn the_measurement_folder_has_the_emulators_merged_elf_and_its_sums_beside_sha256sums() {
    let build = std::fs::read_to_string(firmware_root().join("build.sh")).unwrap();
    let sums = build.find("  (cd \"$mout\" && shasum -a 256 BUILD.txt size.txt g7250-boot.elf g7250-app-a-measurement.elf g7250-app-a-measurement.bin g7250-app-b-measurement.elf g7250-app-b-measurement.bin > SHA256SUMS)\n").expect("SHA256SUMS as it was");
    let merge = build.find("  $tool merge \"$mout/merged-measurement.elf\" \"$mout/g7250-boot.elf\" \"$ma\"\n").expect("the merged ELF from the folder's own boot stage and app-a ELF");
    let emu = build.find("  (cd \"$mout\" && shasum -a 256 BUILD.txt size.txt g7250-boot.elf merged-measurement.elf g7250-app-a-measurement.elf g7250-app-a-measurement.bin g7250-app-b-measurement.elf g7250-app-b-measurement.bin > EMU-SHA256SUMS)\n").expect("EMU-SHA256SUMS");
    assert!(sums < merge && merge < emu, "SHA256SUMS first and unchanged, then the merge, then EMU-SHA256SUMS");
    assert_eq!(build.lines().map(shell_code).filter(|l| l.contains("merged-measurement.elf")).count(), 2, "made once and listed once, never in SHA256SUMS");
    assert!(build.contains("  ma=\"$mout/g7250-app-a-measurement.elf\"\n"), "$ma is the folder's app-a ELF");
}

/// The board half of Table M-6 `rx_lost` (decision 0130; B11.7; gate 252 N1 on 0149): the blocks a
/// DRDY service did not keep reach the ring as lost samples, which Ddc0::pass turns into the
/// sequence skip, byte 30 bit 0 and rx_lost (ddc.rs samples_lost, host-tested). Blocks DL1 shed
/// are found at the next edge served (DrdyWatch: Service::Lost) and pushed as lost, after the
/// block is read and not kept; a block whose 0x04 command failed is pushed as lost too. Neither
/// push may drop out unnoticed.
#[test]
fn every_block_the_drdy_service_does_not_keep_is_pushed_as_lost_for_rx_lost_0130() {
    let rx = board_code("app/src/rx.rs");
    let serve = fn_body(&rx, "unsafefnserve_drdy(bus:&crate::fpga::Bus,n:usize){");
    let m = serve.find("matchlate{").expect("the one match on the watch's answer");
    let take = serve.find("Service::Takeifread=>{").expect("a block taken");
    let unread = serve.find("Service::Take=>RING.push_lost(nasu32),").expect("a block not read: lost, n samples");
    let lost = serve.find("Service::Lost(blocks)=>{ifread{bus.read(b);}RING.push_lost(blocks.saturating_mul(nasu32));}").expect("late or shed blocks: read, not kept, lost");
    assert!(m < take && take < unread && unread < lost, "the arms in order under the one match");
    assert_eq!(serve.matches("RING.push_lost(").count(), 2, "the two losses, and no other");
    assert!(serve.contains("letlate=WATCH.on_drdy("), "the watch decides at every edge served");
}

/// Spec's item (2), gate's terms on the keyer timer (cw_timer.rs on the safety executor):
/// (1) what it may call: the keyer cell (copy in, copy out, the output under the lock), the pure
/// step, the clock, its timer and its wake; no key, unkey, arm, pin, DAC, FPGA bus, SPI6, flash
/// or net. (3) its executor's priority (CEC, P6) below DRDY's EXTI15_10, whose priority nothing
/// lowers from 0. The lock is held without a loop inside it.
#[test]
fn the_keyer_timer_calls_only_its_keyer_cell_and_runs_below_drdy_item_2() {
    let cwt = board_code("app/src/cw_timer.rs");
    // Gate's (1) on TIM7: the ISR copies in, steps once, copies out with the output, programs
    // the next wait; no loop.
    let tick = fn_body(&cwt, "pubfnon_tick(){");
    assert_eq!(
        tick,
        "{lett=embassy_stm32::pac::TIM7;t.sr().write(|w|w.set_uif(false));letsnap=cortex_m::interrupt::free(|cs|CW.borrow(cs).borrow().snapshot());letnow=crate::now().as_micros();let(k,on,next)=g7250_safety::cw_timer::step(&snap,now);cortex_m::interrupt::free(|cs|{ifletSome(o)=CW.borrow(cs).borrow_mut().commit(&snap,k,on){output(o);}});ifletSome(n)=next{letwait=n.saturating_sub(now).clamp(1,MAX_WAIT_US);t.cnt().write(|w|w.set_cnt(0));t.arr().write(|w|w.set_arr(waitasu16));t.cr1().modify(|w|w.set_cen(true));}}"
    );
    assert!(!cwt.contains("loop{") && !cwt.contains("while"), "no loop in the keyer timer");
    // What it may call: the keyer cell, the pure step, the clock, TIM7, the output; (6) no FPGA
    // bus, no DUC lock, nothing that keys.
    for bad in ["safe::", "pa_dac", "spi1", "fpga", "rx::", "net::", "flash", "keyseq", "fault::", "unkey_run", "KEY_RUN", "drive_writer", "duc(", "DUC", "Chip", "embassy_executor", "Signal"] {
        assert!(!cwt.contains(bad), "cw_timer.rs names {bad}");
    }
    // Gate's (3): every critical section a copy (and the output write), no loop.
    assert_eq!(cwt.matches("cortex_m::interrupt::free(").count(), 5, "sync, sync's mirror after the step, force_off, the copy in, the copy out");
    // T-B10-51: on a change, TIM7 is pended and taken (DSB, ISB) before the mirror is read, so
    // the key path sees the keyer as that step left it.
    let sync = fn_body(&cwt, "pubfnsync(");
    let pend = sync.find("cortex_m::peripheral::NVIC::pend(embassy_stm32::interrupt::TIM7);").expect("the pend");
    let bar = sync.find("cortex_m::asm::dsb();cortex_m::asm::isb();").expect("the barriers");
    let mirror = sync.find("*cw=cortex_m::interrupt::free(|cs|CW.borrow(cs).borrow().keyer());").expect("the mirror after the step");
    assert!(pend < bar && bar < mirror, "pend, barriers, then the mirror");
    for body in cwt.split("cortex_m::interrupt::free(").skip(1) {
        let inside = &body[..body.find(");").unwrap_or(body.len())];
        assert!(!inside.contains("loop{") && !inside.contains("while") && !inside.contains(".iter()") && !inside.contains("in0.."), "no loop under the lock: {inside}");
    }
    let main = board_code("app/src/main.rs");
    assert!(main.contains("#[interrupt]#[allow(non_snake_case)]fnTIM7(){cw_timer::on_tick();}"));
    assert!(cwt.contains("embassy_stm32::interrupt::TIM7.set_priority(embassy_stm32::interrupt::Priority::P2);"));
    // TIM7 has no other user (gate's (4)).
    for (f, code) in code_lines() {
        let path = f.to_string_lossy();
        if path.contains("vendor") {
            continue;
        }
        if code.contains("TIM7") && !path.ends_with("board/app/src/cw_timer.rs") {
            assert!(path.ends_with("board/app/src/main.rs") && (code.contains("fn TIM7()") || code.contains("interrupt::TIM7.number()")), "{}: TIM7 is the keyer's alone: {code}", f.display());
        }
    }
    // The read-back asserts the whole layout (gate's (4)): TIM6 0, TIM7 2, CEC 6, the rest 1.
    assert!(main.contains("ifon&(1<<b)!=0&&nvic.ipr[n].read()!=g7250_safety::backstop::irq_priority_byte(n==tim6,n==tim7,n==cec)&&!SEEN.swap(true,core::sync::atomic::Ordering::Relaxed){"));
    assert!(main.contains("backstop::start();cw_timer::start();"));
}

/// B10.7 "DUC I&Q bursts" (0141): every check of 1027 (read_hp) also empties 1029, one datagram at
/// a time with 1027 checked again after each (0054), the keyed status packet first (B9.4); so every
/// stretch of the loop that checks 1027 reads 1029 as often (at least every 2 ms, keyed or not).
#[test]
fn every_check_of_1027_also_reads_1029_one_datagram_between_checks_b10_7_0141() {
    let net = board_code("app/src/net.rs");
    assert_eq!(fn_body(&net, "fnread_hp("), "{read_hp_drained(chip,p2,rx,held,hp_rx,steps).0}", "read_hp is read_hp_drained's check");
    let body = fn_body(&net, "fnread_hp_drained(");
    let first = body.find("letmutlast=check_ticked(chip,p2,rx,hp_rx,steps);letmutany=last;").expect("1027 first, with the tick once due");
    let duc = body.find("for_in0..duc_max{p2.status_keyed(chip);").expect("then 1029, status first");
    // 0142 item 2: two datagrams per check keyed beside a DUC stream; DDC0 first, one at most and
    // none while a DDC0 packet's worth waits.
    // The safety tick from any check once due (A3.10; T-A3-81; emu's proving rerun on 9e0edb2e),
    // after the first 1027 read, each part with 1027 checked after it; DDC0 first is judged after
    // it, so a key or unkey it made counts at this check.
    // DDC0 first: the slot only after a check that found 1027 empty, a check more first if the
    // last one handled packets (0054 item 2; emu's F3 on 9e0edb2e, hp_gap_max_us 2227 at 96).
    assert!(body.starts_with("{crate::wakes::count(crate::wakes::Net::Checks,1);letmutlast=check_ticked(chip,p2,rx,hp_rx,steps);letmutany=last;letfirst=p2.ddc0_first();iffirst&&p2.ddc0_backlog(){iflast{last=read_1027(chip,p2,rx,hp_rx,steps);any|=last;}if!last{p2.ddc0_slot(chip);last=read_1027(chip,p2,rx,hp_rx,steps);any|=last;}}letduc_max=if!first{HP_DUC_PER_PASS}elseifp2.ddc0_backlog(){p2.duc_check_held(chip,crate::now_ms());0}else{1};"), "{body}");
    let p2c = board_code("app/src/p2.rs");
    // Once 2 ms old, or at a pending unkey's RF-gone time (session::safety_tick_due; T-A3-76).
    assert_eq!(fn_body(&p2c, "pubfnsafety_tick_due(&self,now_us:u64)->bool{"), "{g7250_radio::session::safety_tick_due(now_us,self.safety_tick_us,self.safety_due_us())}");
    let lim = fn_body(&p2c, "pubfntick_limits(&mutself,chip:&mutChip,now:u64){");
    // ...and its stamp for A3.6 "Stall while keyed" right after (0147 (b)).
    assert!(lim.ends_with("crate::backstop::stamp_tick();}"), "the stall stamp at every tick_limits' end");
    // The safety tick's time at tick_key's start, before the key path's tick polls the unkey's RF
    // gone (emu's T-A3-76 on f43176d2: taken at tick_limits' end, an RF-gone time in between
    // counted as judged, and RF gone came at the next status packet, 2 ms late).
    let key = fn_body(&p2c, "pubfntick_key(&mutself,chip:&mutChip,now:u64){");
    assert!(key.starts_with("{self.end_if_link_down(chip,now);self.safety_tick_us=crate::now().as_micros();"), "the tick's time right after the down-link end: {key}");
    assert!(key.find("self.safety_tick_us=").unwrap() < key.find("self.key.tick(").expect("the key path's tick"), "before the RF-gone poll");
    assert_eq!(p2c.matches("self.safety_tick_us=").count(), 1);
    let recv = body.find("letd=matchchip.udp_recv(crate::p2::S1029,&mutrx[..want]){Ok(Some(d))=>d,Ok(None)=>return(any,!first||!last),Err(_)=>break,};").expect("the 1029 read; drained only when it found 1029 empty, and with DDC0 first the last 1027 check empty too");
    let act = body.find("p2.duc_iq(chip,(d.src_ip,d.src_port),&rx[..d.len],").expect("into the FIFO");
    let again = body.find("last=check_ticked(chip,p2,rx,hp_rx,steps);any|=last;if!first&&p2.keyed_slot_ok(){p2.ddc0_slot(chip);last=read_1027(chip,p2,rx,hp_rx,steps);any|=last;}}(any,first&&!last)").expect("1027 again after each, then keyed the bounded DDC0 slot of 0145 (c) with 1027 after it; the cap is no drained end unless DDC0 is first");
    // 0145 (c): the keyed slot only in the DUC's slack (the FIFO at least 5 ms ahead), keyed beside
    // a DUC stream with DDC0 running (not paused) and a packet waiting; one packet (ddc0_slot's
    // cap is DDC0_PER_SLOT while transmitting).
    let p2c = board_code("app/src/p2.rs");
    assert_eq!(fn_body(&p2c, "pubfnkeyed_slot_ok(&self)->bool{"), "{self.keyed_beside_duc()&&self.regs.stream_statusasu8==g7250_radio::stream::RUNNING&&self.ddc0_backlog()&&g7250_radio::ddc::keyed_slot_allowed(duc(|f|f.len_samples()))}");
    assert!(first < duc && duc < recv && recv < act && act < again);
    // One drained end for each way of reading 1029 (item 3: overlapped, or read then handled).
    assert_eq!(body.matches("return(any,!first||!last)").count(), 2, "one drained end each");
    assert_eq!(body.matches("any|=read_1027(").count(), 0, "every check sets last");
    assert!(net.matches("read_hp(&mutchip,p2,&mutrx,&mutheld,&muthp_rx,&mutsteps)").count() >= 9, "the check points");
}

/// The MCU watchdog's feeder must run under any network load (emu's 0142 runs, ek42: a DUC I&Q
/// stream made every net pass a handled one, the path back to the pass start had no await, the
/// watchdog task never ran and the IWDG reset the MCU 2 s in). The net loop's pass starts with an
/// executor round, so every path back to it yields; the watchdog task (main.rs) refreshes the
/// IWDG and notes the refresh for GET_STATS wdg_gap_max_ms. The board loop is not host-tested, so
/// the text is checked here.
#[test]
fn every_net_pass_starts_with_an_executor_round_so_the_watchdog_task_runs_emu_0142() {
    let net = std::fs::read_to_string(firmware_root().join("board/app/src/net.rs")).unwrap();
    let lines: Vec<&str> = net.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with("//")).collect();
    let at = lines.iter().position(|l| *l == "let pass_start = crate::now();").expect("the pass start");
    assert_eq!(lines[at - 1], "embassy_futures::yield_now().await;", "the pass starts with an executor round");
    assert_eq!(lines[at - 2], "crate::wakes::net_busy_stop();", "only the net task's busy stretch closed before it (keyed 48's P4-c)");
    assert_eq!(lines[at - 3], "loop {", "right at the top of the loop, before anything of the pass");
    assert!(net.contains("server.stats.wdg_gap_max_ms = crate::update::watchdog_gap_max_ms() as u64;"));
    let main = std::fs::read_to_string(firmware_root().join("board/app/src/main.rs")).unwrap();
    let pet = main.find("        wd.pet();\n        g7250_board::flash::iwdg_refreshed_now();\n        update::watchdog_petted(crate::now_ms());").expect("the refresh, then its notes");
    assert!(main[..pet].contains("async fn watchdog("), "in the watchdog task");
    assert_eq!(main.matches("update::watchdog_petted(").count(), 1, "noted by the watchdog task only");
}

/// wdg_gap_max_ms is the longest time between two refreshes of the IWDG, every refresh counted
/// (openg7250 on emu's f7a89436 count: the flash wait loop refreshes it too, so a step with an
/// erase past the give-up showed 8.1 s where the IWDG went unfed for about 100 ms). Every IWDG
/// refresh in the firmware is followed at once by its record: the two IWDG1_KR writes of
/// flash.rs's wait loop, and every `wd.pet()` of main.rs. Only flash.rs touches the tracker.
/// The boot stage refreshes through flash.rs's wait loop only.
#[test]
fn every_iwdg_refresh_is_recorded_for_wdg_gap_max_ms() {
    let flash = board_code("common/src/flash.rs");
    let kr = "wr(IWDG1_KRas*mutu32,0xAAAA);";
    assert_eq!(flash.matches(kr).count(), 2, "flash.rs's two IWDG refreshes");
    for (i, _) in flash.match_indices(kr) {
        assert!(flash[i + kr.len()..].starts_with("iwdg_refreshed(rd(DWT_CYCCNTas*constu32));"), "an IWDG refresh without its record");
    }
    assert_eq!(flash.matches("iwdg_refreshed(").count(), 4, "the definition, the two in the wait loop, iwdg_refreshed_now's");
    assert!(fn_body(&flash, "unsafefnwait_and_lock(").matches("iwdg_refreshed(").count() == 2);
    assert!(flash.contains("#[inline(always)]unsafefniwdg_refreshed(now:u32){"), "inline: the RAM routines call it");
    assert!(flash.contains("staticmutWDG_GAP:g7250_safety::wdg_gap::WdgGap="));
    assert!(fn_body(&flash, "pubfniwdg_refreshed_now(").contains("cortex_m::interrupt::free(|_|unsafe{iwdg_refreshed(cycles_now())})"), "the task's record masked");
    let main = board_code("app/src/main.rs");
    let pets = main.matches("wd.pet();").count();
    assert_eq!(pets, 3, "main.rs's refreshes: start, the fill test build, the watchdog task");
    assert_eq!(main.matches("wd.pet();g7250_board::flash::iwdg_refreshed_now();").count(), pets, "a wd.pet() without its record");
    assert!(main.contains("g7250_board::flash::cycle_counter_on();letmutwd=IndependentWatchdog::new("), "the cycle counter runs before the first refresh");
    for (f, code) in code_lines() {
        let path = f.to_string_lossy();
        if code.contains("WDG_GAP") || code.contains("IWDG1_KR") {
            assert!(path.ends_with("board/common/src/flash.rs"), "{} touches the IWDG or the gap tracker: {code}", f.display());
        }
        if code.contains(".pet()") {
            assert!(path.ends_with("board/app/src/main.rs"), "{} refreshes the IWDG: {code}", f.display());
        }
    }
    let update = board_code("app/src/update.rs");
    assert_eq!(fn_body(&update, "pubfnwatchdog_gap_max_ms()->u32{"), "{g7250_board::flash::wdg_gap_max_ms()}");
}

/// B10.7 "DDC0 beside a DUC stream" item 3 (0142; emu's 0142 runs, ek45 on 8f62d9e2: unkeyed, a
/// host's DUC I&Q at 192 kS/s read whole took 65 % of the SPI). While TX is not armed (not armed,
/// not keyed: P2::duc_header_only) the net loop reads a 1029 datagram only as far as its sequence
/// number (session::DUC_DISCARD_BYTES), at both of its 1029 reads; the datagram keeps its length
/// for B11.3's check, the owner check, the gap counter and the counts run as for a whole one, and
/// the samples never reach the FIFO. From the arm on the datagram is read whole. The board is not
/// host-tested, so the text is checked here.
#[test]
fn a_1029_datagram_is_read_only_to_its_sequence_number_while_tx_is_not_armed_0142_item_3() {
    let p2 = board_code("app/src/p2.rs");
    assert_eq!(fn_body(&p2, "pubfnduc_header_only(&self)->bool{"), "{self.tx.state()!=g7250_safety::tx::ArmState::Armed&&self.tx.keyed().is_none()&&self.key.keyed().is_none()}");
    let duc_iq = fn_body(&p2, "pubfnduc_iq_cpu(");
    let gap = duc_iq.find("self.gaps_1029.on(").expect("the gap counter");
    let ok = duc_iq.find("letok=self.session.owner()==Some(from)&&self.duc_takes_iq();").expect("the FIFO's own test");
    let part = duc_iq.find("if!whole{returnold_owner;}").expect("a header-only read never reaches the FIFO");
    let push = duc_iq.find("letr=f.push_with(p,now,power);").expect("the FIFO");
    assert!(gap < ok && ok < part && part < push, "gap counter and counts first, then no FIFO for a part read");
    let net = board_code("app/src/net.rs");
    assert_eq!(fn_body(&net, "fnduc_want(p2:&crate::p2::P2,all:usize)->usize{"), "{ifp2.duc_header_only(){g7250_radio::session::DUC_DISCARD_BYTES.min(all)}else{all}}");
    assert!(fn_body(&net, "fnduc_whole(").contains("rx[d.len..full].fill(0);"), "the datagram keeps its length");
    assert_eq!(net.matches("duc_want(p2,rx.len())").count(), 2, "read_hp_drained and the pass's 1029 entries");
    assert!(net.contains("crate::p2::S1029=>duc_want(p2,rx.len()),"), "the pass's 1029 entries");
    assert!(net.contains("ifd.truncated>0&&want<rx.len(){"), "the pass zeroes the rest as for 1027");
    let body = fn_body(&net, "fnread_hp_drained(");
    assert!(body.contains("letwant=duc_want(p2,rx.len());letwhole=want==rx.len();"));
    assert!(body.contains("p2.duc_iq(chip,(d.src_ip,d.src_port),&rx[..d.len],whole,"));
    assert!(net.contains("(crate::p2::S1029,None)=>p2.duc_iq(&mutchip,from,&rx[..d.len],want==rx.len(),now),"));
}

/// The flash budget (fw-m4, 20 Dec): SHA-256 in sha2's compact software form saves 6.6 KB of the
/// application slot. The board's cargo config and the host tests' carry the same two cfgs, so the
/// known-answer tests of g7250-proto (mgmt::auth) run the backend the image uses.
#[test]
fn the_board_and_the_host_tests_build_sha256_in_the_same_compact_form() {
    let board = std::fs::read_to_string(firmware_root().join("board/.cargo/config.toml")).unwrap();
    let host = std::fs::read_to_string(firmware_root().join(".cargo/config.toml")).unwrap();
    for cfg in [r#""--cfg", "sha2_backend=\"soft\"""#, r#""--cfg", "sha2_backend_soft=\"compact\"""#] {
        assert!(board.contains(cfg), "board/.cargo/config.toml: {cfg}");
        assert!(host.contains(cfg), ".cargo/config.toml: {cfg}");
    }
    assert!(board.contains(r#""-C", "link-arg=-Tlink.x", "-C", "link-arg=--nmagic""#), "the board's link arguments kept");
}

/// Fw-m4's 1a (T-A3-81 (b) and (c); A3.10, Table A3-2: at most 10 ms from the threshold to the
/// action): the limits take a new reading at every safety tick (telemetry::fresh), not the
/// published one of telemetry::latest with its 10 ms cadence, which stays for the TLM_* registers,
/// the status packet and SENSORS_RAW (B9.4).
#[test]
fn the_limits_take_a_new_reading_at_every_tick_and_the_registers_the_published_one() {
    let tel = board_code("app/src/telemetry.rs");
    let step = fn_body(&tel, "pubfnlimits_step(");
    assert!(step.contains("letraw=fresh();") && step.contains("letraw=fresh();letpublished=published();"), "limits_step's readings");
    assert!(step.contains("letown=published==raw;let(s,regs)=limits_input_cal(raw.as_ref(),laws,now,own);") && step.contains("limits_input_cal(published.as_ref(),pub_laws,now,true)"), "the sample from the new reading, its registers only when it is the published one (0152 (a)), else the published one's");
    let fresh = fn_body(&tel, "pubfnfresh()->Option<Raw>{");
    assert!(fresh.contains("letraw=convert_all()?;"), "fresh converts at every call");
    assert!(fresh.contains(">=pending::SENSOR_READ_MS{publish(raw,now);}"), "fresh publishes at the published cadence only");
    // 0152 (a) S5: the status packet takes the published words as they stand, with no conversion.
    let published = fn_body(&tel, "pubfnpublished()->Option<Raw>{");
    assert!(!published.contains("convert"), "published converts nothing");
    let p2s = board_code("app/src/p2.rs");
    assert!(p2s.contains("raw:crate::telemetry::published(),") && !tel.contains("fnlatest("), "the status packet's words from published()");
    // Only limits_step takes the new reading.
    let app = firmware_root().join("board/app/src");
    let mut n = 0;
    for e in std::fs::read_dir(&app).unwrap() {
        let p = e.unwrap().path();
        if p.extension().is_some_and(|x| x == "rs") {
            // Calls only, whole names: refresh() and the like are other functions, and the
            // definition reads "pubfnfresh()" with the whitespace removed.
            let code = code_of(&std::fs::read_to_string(&p).unwrap());
            n += code.match_indices("fresh()").filter(|(i, _)| *i == 0 || !code.as_bytes()[i - 1].is_ascii_alphanumeric() && code.as_bytes()[i - 1] != b'_').count();
        }
    }
    assert_eq!(n, 1, "fresh() called in limits_step only");
}

/// Item 3 (gate review 172): the overlapped 1029 read's window. Between the read's start
/// (`udp_recv_start`) and its end (`RecvPending::finish`) only the CPU's handling of the datagram
/// before runs. `pending` holds the Ch394 (a borrow, so any chip call there would not compile);
/// the window's code names no `chip`, handles through DucHeld::handle_cpu and P2::duc_iq_cpu,
/// neither of which takes the chip; the held buffer is refilled only by `finish`, after it was
/// handled. The switch back is the build feature duc-read-blocking.
#[test]
fn the_overlapped_duc_read_runs_only_cpu_work_in_its_window_item_3() {
    let net = board_code("app/src/net.rs");
    let body = fn_body(&net, "fnread_hp_drained(");
    let from = body.find("leth=crate::now();let(handled,notice)=held.handle_cpu(p2);").expect("the handling first in the window");
    let to = body.find("letr=pending.finish(&mutheld.data);").expect("the read's end");
    assert!(from < to, "handled, then the buffer refilled");
    assert!(body.contains("matchchip.udp_recv_start(crate::p2::S1029,want){Ok(Some(pending))=>{leth=crate::now();"), "the read's start, the window in its arm");
    let window = &body[from..to];
    assert!(!window.contains("chip") && !window.contains("p2.duc_iq("), "no chip access in the window: {window}");
    // After the window, its results out with no borrow; the notice once the match has ended.
    let after = &body[to..];
    assert!(after.starts_with("letr=pending.finish(&mutheld.data);out=Some((r.map_err(|_|()),handled,handled_us,notice));}Ok(None)=>drained=true,Err(_)=>{}}letSome((r,handled,handled_us,notice))=outelse{duc_flush(chip,p2,held,steps);ifdrained{return(any,!first||!last);}break;};ifletSome(from)=notice{p2.duc_old_owner(chip,from,"), "the notice after the read's end: {after}");
    let handle = fn_body(&net, "fnhandle_cpu(&mutself,p2:&mutcrate::p2::P2)->(bool,Option<g7250_radio::session::Addr>){");
    assert!(!handle.contains("chip") && handle.contains("p2.duc_iq_cpu(from,&self.data[..len],whole,"), "handle_cpu: the CPU only");
    let p2 = board_code("app/src/p2.rs");
    let cpu = fn_body(&p2, "pubfnduc_iq_cpu(&mutself,from:Addr,p:&[u8],whole:bool,now:u64)->bool{");
    assert!(!cpu.contains("chip") && !cpu.contains("send"), "duc_iq_cpu touches no chip");
    assert_eq!(fn_body(&p2, "pubfnduc_iq(&mutself,chip:&mutChip,from:Addr,p:&[u8],whole:bool,now:u64){"), "{ifself.duc_iq_cpu(from,p,whole,now){self.old_owner_packet(chip,from,now);}}", "duc_iq is duc_iq_cpu and the notice");
    // The held buffer: written by hold (after finish) and finish only, read by handle_cpu.
    assert_eq!(net.matches("held.data").count(), 1, "finish is the only writer outside DucHeld");
    assert_eq!(net.matches("self.data").count(), 2, "hold and handle_cpu");
    // The overlap: keyed beside a DUC stream, DDC0 not first, unless the switch-back feature.
    assert!(net.contains("pubconstDUC_READ_OVERLAP:bool=!cfg!(feature=\"duc-read-blocking\");"));
    assert_eq!(fn_body(&net, "fnduc_overlap(p2:&crate::p2::P2,first:bool)->bool{"), "{DUC_READ_OVERLAP&&!first&&p2.keyed_beside_duc()}");
    // A held datagram is handled before every other 1029 read and before each sleep.
    assert!(body.contains("letoverlap=duc_overlap(p2,first);if!overlap{duc_flush(chip,p2,held,steps);}"), "before read_hp_drained's blocking reads");
    assert_eq!(net.matches("letr=pending.finish(").count(), 1);
    assert_eq!(net.matches("chip.udp_recv(crate::p2::S1029,").count(), 1, "read_hp_drained's blocking read; the pass's entry reads `sock`");
    assert!(net.contains("ifsock==crate::p2::S1029{ifduc_overlap(p2,false){handled|=read_hp(") && net.contains("}duc_flush(&mutchip,p2,&mutheld,&mutsteps);}"), "the pass's 1029 entry");
    assert_eq!(net.matches("let_=chip.complete();duc_flush(&mutchip,p2,&mutheld,&mutsteps);").count(), 2, "both sleeps flush");
    let cargo = std::fs::read_to_string(firmware_root().join("board/app/Cargo.toml")).unwrap();
    assert!(cargo.contains("\nduc-read-blocking = []\n"), "the feature");
    let build = std::fs::read_to_string(firmware_root().join("build.sh")).unwrap();
    assert!(build.contains("--features duc-read-blocking"), "build.sh builds the switch-back image");
}

/// Gate review 172 C2: nothing but the net task reaches the chip bus, its BDMA channels or the
/// chip select while a read is open. SPI6, its pins and channels, CsDevice and the CH394 driver
/// are named only in net.rs, p2.rs (the net task's P2, `Chip`) and main.rs's one line that hands
/// the peripherals to net::run; the net task runs on the thread-mode executor. The only other
/// executor (SAFETY_EXECUTOR, interrupt CEC) runs only tx_path, which names none of them; the
/// only `#[interrupt]` is CEC's; the interrupts net.rs binds are the BDMA channels' own handlers
/// (embassy's, for the transfer itself) and EXTI15_10 (the DRDY service in rx.rs, over the FPGA
/// bus in fpga.rs, and embassy's EXTI waker), and rx.rs and fpga.rs name none of them.
#[test]
fn no_interrupt_or_other_executor_reaches_the_chip_bus_gate_172_c2() {
    let names = ["SPI6", "PG15", "PG13", "PG14", "PG12", "BDMA", "CsDevice", "Ch394", "g7250_ch394", "Chip", "SPI6_DMA", "DEFERRED"];
    for dir in ["board/app/src", "board/common/src"] {
        for e in std::fs::read_dir(firmware_root().join(dir)).unwrap() {
            let p = e.unwrap().path();
            let f = p.file_name().unwrap().to_string_lossy().to_string();
            if !f.ends_with(".rs") || (dir == "board/app/src" && ["net.rs", "p2.rs", "main.rs"].contains(&f.as_str())) {
                continue;
            }
            let code = code_of(&std::fs::read_to_string(&p).unwrap());
            for n in names {
                // `Chip` is also part of other words (ChipSelect); whole words only.
                let hit = code.match_indices(n).any(|(i, _)| {
                    let b = code.as_bytes();
                    let before = i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_');
                    let j = i + n.len();
                    let after = j >= b.len() || !(b[j].is_ascii_alphanumeric() || b[j] == b'_');
                    before && after
                });
                assert!(!hit, "{dir}/{f} names {n}");
            }
        }
    }
    let main = board_code("app/src/main.rs");
    for n in ["SPI6", "PG15", "BDMA", "Ch394", "CsDevice", "Chip"] {
        let hits: Vec<usize> = main.match_indices(n).map(|(i, _)| i).collect();
        let pins = main.find("letpins=net::NetPins{").expect("the hand-over");
        let end = pins + main[pins..].find("};").unwrap();
        assert!(hits.iter().all(|&i| i > pins && i < end), "main.rs names {n} outside the hand-over to net::run");
    }
    assert!(main.contains("spawner.spawn(net::run(pins,"), "the net task on the thread-mode executor");
    // The interrupt executor runs tx_path and the keyer timer (spec's item (2), gate's terms),
    // which names none of the chip's bus either.
    assert_eq!(main.matches("safety.spawn(").count(), 1);
    assert!(main.contains("safety.spawn(tx_path().unwrap());"), "the interrupt executor runs tx_path only (the keyer is on TIM7)");
    let cwt = board_code("app/src/cw_timer.rs");
    for n in ["chip", "net::", "p2", "SPI6", "BDMA", "Ch394", "CsDevice"] {
        assert!(!cwt.contains(n), "cw_timer.rs names {n}");
    }
    let tx = fn_body(&main, "asyncfntx_path(){");
    for n in ["chip", "net::", "p2", "SPI6", "BDMA"] {
        assert!(!tx.contains(n), "tx_path names {n}");
    }
    // CEC (the safety executor) and TIM6_DAC (A3.6's backstop, spec ba97dbad), neither naming
    // the chip's bus.
    assert_eq!(main.matches("#[interrupt]").count(), 3, "CEC, the backstop's TIM6 and the keyer's TIM7 only");
    assert!(main.contains("#[interrupt]#[allow(non_snake_case)]fnTIM6_DAC(){backstop::on_tick();}"));
    let net = board_code("app/src/net.rs");
    assert!(net.contains("BDMA_CHANNEL0=>embassy_stm32::dma::InterruptHandler<embassy_stm32::peripherals::BDMA_CH0>;BDMA_CHANNEL1=>embassy_stm32::dma::InterruptHandler<embassy_stm32::peripherals::BDMA_CH1>;"), "the channels' own handlers");
    // ExtiEnter and ExtiLeave (wakes.rs, openg7250's P0) only read the cycle counter and count;
    // wakes.rs names none of the chip bus's names (the loop above).
    // Keyed 48's M1: the DRDY service, then the CH394 INT#'s own handler (line 13 only); embassy's
    // EXTI handler is not bound, so nothing on the vector masks line 10.
    assert!(net.contains("EXTI15_10=>crate::wakes::ExtiEnter,crate::rx::DrdyHandler,Ch394IntHandler,crate::wakes::ExtiLeave;"), "EXTI15_10: the DRDY service and the INT# handler, between the load line's two counters");
    assert_eq!(net.matches("unsafeimpl").count(), 0, "no binding by hand");
    assert_eq!(net.matches("bind_interrupts!(").count(), 2);
}

/// Item 2 E: limits_step takes the published reading's registers from a cache while the
/// published reading, the band and the calibration are unchanged (the registers depend on nothing
/// else: radio telemetry's item 2 E test). Every write of P-SEN-1 or P-SEN-6 bumps the generation,
/// and the cache is written at every step with the key it was made under.
#[test]
fn the_published_registers_cache_is_keyed_on_the_reading_the_band_and_the_calibration_item_2_e() {
    let tel = board_code("app/src/telemetry.rs");
    assert!(fn_body(&tel, "pubfnset_p_sen_1(").ends_with("cal_changed();}"), "a P-SEN-1 write bumps the generation");
    assert!(fn_body(&tel, "pubfnset_p_sen_6(").ends_with("cal_changed();}"), "a P-SEN-6 write bumps the generation");
    assert_eq!(tel.matches("cal_changed();").count(), 2);
    assert_eq!(tel.matches("CAL.lock(|c|*c.borrow_mut()=p)").count(), 1, "one writer of CAL");
    assert_eq!(tel.matches("P6.lock(|c|*c.borrow_mut()=p)").count(), 1, "one writer of P6");
    let step = fn_body(&tel, "pubfnlimits_step(");
    assert!(step.contains("filter(|&(p,b,g,_)|p==published&&b==band&&g==generation)"), "the key");
    assert!(step.contains("letregs=matchcached{_ifown=>regs,Some(r)=>r,None=>{letpub_own;letpub_laws=iffollows{pub_own=sensor_cal_in_force(c.as_ref(),p6.as_ref(),band,published.as_ref());&pub_own}else{laws};limits_input_cal(published.as_ref(),pub_laws,now,true).1}};"), "the order");
    // Item D: the laws kept by generation and band only where they do not follow the reading.
    assert!(step.contains("letfollows=sensor_cal_follows_reading(c.as_ref(),band);"));
    assert!(step.contains("if!l.as_ref().is_some_and(|(g,b,_)|*g==generation&&*b==band){*l=Some((generation,band,sensor_cal_in_force(c.as_ref(),p6.as_ref(),band,None)));}"), "rebuilt on a new generation or band");
    assert!(step.contains("letlaws=iffollows{own=sensor_cal_in_force(c.as_ref(),p6.as_ref(),band,raw.as_ref());&own}"), "the reading's own laws where they follow it");
    assert!(step.contains("PUB_REGS.lock(|r|*r.borrow_mut()=Some((published,band,generation,regs)));"), "stored with its key");
}


/// B10.7 "DDC0 beside a DUC stream" item 1 (0145 (c); emu's proving job on 3683aa56, T-B10-58):
/// while DDC0 runs keyed beside a DUC stream and waits for the keyed slot, the safety tick's
/// tick_limits runs Ddc0::wait_drop, so the ring keeps its newest samples and what it cannot keep
/// is counted as it happens (rx_lost, the 1035 number, byte 30 bit 0); the keyed pause keeps its
/// own drain. Host-tested in radio tests/ddc0_path.rs.
#[test]
fn while_ddc0_waits_keyed_beside_a_duc_stream_the_safety_tick_drops_and_counts_0145_c() {
    let p2 = board_code("app/src/p2.rs");
    let lim = fn_body(&p2, "pubfntick_limits(&mutself,chip:&mutChip,now:u64){");
    assert!(lim.contains("ifself.ddc0.paused()||g7250_radio::ddc::keyed_pause(self.regs.stream_statusasu8){self.ddc0_pass(chip,0);}elseifself.keyed_beside_duc()&&self.regs.stream_statusasu8==g7250_radio::stream::RUNNING{let_=unsafe{self.ddc0.wait_drop(&crate::rx::RING)};}"), "the keyed pause's drain, else the waiting pass");
    assert_eq!(p2.matches("wait_drop(").count(), 1);
}

/// 0146 (a) (B6.1, A3.5; [HIS] HIS 80): the one 0x01 write checks byte 0 bit 2 first; a frame with
/// it set is not written and enters the fault state with INTERNAL_ERROR (frame-tx-bit).
/// rx_frame::frame_writable and the P-RX-2 decode refusal are host-tested in g7250-safety.
#[test]
fn the_one_0x01_write_checks_the_tx_enable_bit_first_and_faults_0146() {
    let rx = board_code("app/src/rx.rs");
    let w = fn_body(&rx, "fnwrite_config(permit:&g7250_safety::fpga_gate::BusPermit,f:&[u8;24])->bool{");
    assert!(w.starts_with("{if!g7250_safety::rx_frame::frame_writable(f){crate::fault::raise_internal(g7250_safety::fault::internal::FRAME_TX_BIT);returnfalse;}letbus=crate::fpga::Bus::open(permit);"), "the check before the bus: {w}");
}


/// openg7250 on the AXI RAM at 94 % (1594966a): the DUC FIFO (p2::DUC, about 30 KB) is in DTCM,
/// out of the AXI RAM of the stack. DTCM is NOLOAD and zeroed by main before anything runs, so the
/// FIFO's initializer is never applied there: its empty state is all-zero bytes (duc_fifo tests).
/// board/check-dtcm.py checks the symbol's address in each image.
#[test]
fn the_duc_fifo_is_in_dtcm_zeroed_by_main_before_any_task() {
    let p2 = board_code("app/src/p2.rs");
    assert!(p2.contains("#[unsafe(link_section=\".dtcm\")]staticDUC:Mutex<ThreadModeRawMutex,RefCell<DucFifo<20>>>"), "p2::DUC in .dtcm");
    let main = board_code("app/src/main.rs");
    let clear = main.find("rx::clear_dtcm();").expect("main zeroes DTCM");
    let spawn = main.find("spawner.spawn(").expect("the first spawn");
    let safety = main.find("safety.spawn(").expect("the safety executor's spawn");
    assert!(clear < spawn && clear < safety, "DTCM zeroed before any task runs");
    let fifo = std::fs::read_to_string(firmware_root().join("crates/radio/src/duc_fifo.rs")).unwrap();
    let body = &fifo[fifo.find("pub struct DucFifo<const N: usize> {").unwrap()..];
    let body = &body[..body.find("\n}").unwrap()];
    assert!(!body.contains("Option<"), "no Option field: its none is not all-zero bytes by contract");
}

/// openg7250 on the flash at 87.7 %: println! is one call to console::print_line, kept out of
/// line, which writes the text and then "\n" (write_str's "\r\n"), the bytes writeln! gave.
#[test]
fn println_is_one_out_of_line_call_with_writeln_s_bytes() {
    let c = board_code("common/src/console.rs");
    assert!(c.contains("macro_rules!println{($($arg:tt)*)=>{{$crate::console::print_line(format_args!($($arg)*));}};}"), "the macro");
    assert!(c.contains("#[inline(never)]pubfnprint_line(args:core::fmt::Arguments){usecore::fmt::Writeas_;let_=Console.write_fmt(args);let_=Console.write_str(\"\\n\");}"), "the line: text, then the line end");
}

/// Keyed 48's P4-b (openg7250's go): every byte over SPI6 counts in spi_bytes_ps, from the one
/// place each transfer starts: `transaction` (every op), and the BDMA paths of `start_write` and
/// `start_read` that do not go through it (their short paths do). finish_read and finish_write
/// only end a transfer counted at its start.
#[test]
fn every_spi6_transfer_counts_in_spi_bytes_ps_once_p4_b() {
    let net = board_code("app/src/net.rs");
    assert_eq!(net.matches("spi_bytes(").count(), 4, "the counter and its three calls");
    assert!(fn_body(&net, "fntransaction(&mutself,ops:&mut[Operation<'_,u8>])->Result<(),spi::Error>{").starts_with("{g7250_ch394::DeferredWrite::finish_write(self)?;spi_bytes(ops.iter().map("), "transaction: every op, at its start");
    let w = fn_body(&net, "fnstart_write(&mutself,head:&[u8],data:&[u8])->Result<bool,spi::Error>{");
    assert_eq!(w.matches("spi_bytes(h.len()+data.len());").count(), 1, "start_write's BDMA path");
    assert!(w.find("returnself.transaction(").unwrap() < w.find("spi_bytes(").unwrap(), "its short path counted by transaction, not twice");
    let r = fn_body(&net, "fnstart_read(&mutself,head:&[u8],len:usize)->Result<bool,spi::Error>{");
    assert_eq!(r.matches("spi_bytes(h.len()+len);").count(), 1, "start_read's BDMA path");
    assert!(r.find("returnOk(false);").unwrap() < r.find("spi_bytes(").unwrap(), "its short path read by finish_read's transaction, counted there");
    assert!(!fn_body(&net, "fnfinish_read(&mutself,head:&[u8],out:&mut[u8])->Result<(),spi::Error>{").contains("spi_bytes("));
    assert!(net.contains("fnpass_end(kind:g7250_radio::mgmt::PassKind,total_us:u64){crate::wakes::count(crate::wakes::Net::PassUs,total_us);"), "pass_us_ps: every pass that ends");
}

/// Keyed 48's P4-c: the net task's busy time is its passes, not the time from a wake to the next
/// sleep: the stretch stops before each pass's executor round and starts after it, a sleep ends it
/// (net_sleep, the only wake count), and the roll splits a stretch open at it.
#[test]
fn busy_net_counts_the_passes_and_stays_under_a_second_p4_c() {
    let net = board_code("app/src/net.rs");
    assert_eq!(net.matches("crate::wakes::net_sleep();").count(), 2, "both sleeps");
    assert!(!net.contains("crate::wakes::note(crate::wakes::Task::Net,"), "no busy time from a wake to a sleep");
    assert_eq!(net.matches("crate::wakes::net_busy_start(").count(), 1);
    assert_eq!(net.matches("crate::wakes::net_busy_stop(").count(), 1);
    let wakes = board_code("app/src/wakes.rs");
    let roll = fn_body(&wakes, "pubfnroll(){");
    assert!(roll.contains("ifNET_OPEN.load(Relaxed){BUSY_US[Task::Netasusize].fetch_add(now_us.wrapping_sub(NET_FROM.load(Relaxed)),Relaxed);NET_FROM.store(now_us,Relaxed);}"), "the open stretch split at the roll");
    assert!(roll.contains("BUSY_US[Task::Netasusize].store(g7250_radio::mgmt::busy_per_s(net,window),Relaxed);"), "the window's share, at most 1e6");
    // window_us (gate on emu's T-B10-58 run on 943d0290): the same window, stored before the
    // counts roll over, so the line's window is the one its counts cover.
    let w = roll.find("NET[Net::WindowUsasusize].store(window,Relaxed);").expect("window_us from the roll's window");
    assert!(w < roll.find("LAST_NET[i].store(NET[i].swap(0,Relaxed),Relaxed);").expect("the counts roll"), "stored before the roll-over");
}

/// Keyed 48's (b') (openg7250's go): the load line at every roll while keyed and the first after
/// (mgmt::KeyedLines, host-tested), asked with P2's B9.4 "transmitting" and the roll count, which
/// the roll raises only after the new rates are in place; either rule's line tells KeyedLines.
#[test]
fn the_load_line_follows_the_rolls_while_keyed_b() {
    let net = board_code("app/src/net.rs");
    assert_eq!(net.matches("letkeyed_due=keyed_lines.due(p2.transmitting(),crate::wakes::rolls());").count(), 1);
    assert_eq!(net.matches("ifkeyed_due||g7250_radio::mgmt::load_report_due(last_load_ms,now_load,crate::rx::on()){last_load_ms=Some(now_load);keyed_lines.printed(p2.transmitting(),crate::wakes::rolls());server.stats.limits_gap_max_us=crate::telemetry::take_limits_gap_max_us()asu64;load_line(&mutchip,p2,&mutrx,&mutheld,&muthp_rx,&mutsteps,&server.stats);").count(), 1);
    let wakes = board_code("app/src/wakes.rs");
    let roll = fn_body(&wakes, "pubfnroll(){");
    assert!(roll.ends_with("ROLLS.fetch_add(1,Relaxed);}"), "the count last, after the rates");
    assert_eq!(wakes.matches("ROLLS.fetch_add(").count(), 1, "raised by the roll alone");
}

/// Gate 594 N1 on C: Sample::missing is all-or-nothing (every input when the reading failed,
/// else none), which is what LIMIT_SENSOR's trip fits. A single-input miss would need its fed
/// row's id and bits (spec 37d264e1), so the mask has one setter, limits_input_cal, and only those
/// two values; no board or radio code sets it otherwise.
#[test]
fn the_sample_missing_mask_is_all_or_nothing_c_n1() {
    let r = code_of(&std::fs::read_to_string(firmware_root().join("crates/radio/src/telemetry.rs")).unwrap());
    assert_eq!(r.matches("missing:ifraw.is_none(){g7250_safety::limits::missing::ALL}else{0},").count(), 1, "the one setter: every input or none");
    let mut setters = 0;
    for dir in ["crates/radio/src", "board/app/src", "board/common/src", "crates/safety/src"] {
        for e in std::fs::read_dir(firmware_root().join(dir)).unwrap() {
            let p = e.unwrap().path();
            if p.extension().is_some_and(|x| x == "rs") {
                let c = code_of(&std::fs::read_to_string(&p).unwrap());
                // Production code only: a file's test module follows its #[cfg(test)].
                let prod = c.split("#[cfg(test)]").next().unwrap();
                // "missing:" less the paths "missing::" and the typed declarations "missing:u8" (the
                // field and unjudged_rows' parameter).
                setters += prod.matches("missing:").count() - prod.matches("missing::").count() - prod.matches("missing:u8").count();
            }
        }
    }
    assert_eq!(setters, 1, "Sample::missing set in one place");
}

/// The limits-gap measure (gate on the net-task sections): limits_step's first statements take
/// the step's time on the backstop's TIM6 clock (not embassy's time, not the DWT counter) for
/// armed or keyed steps; the maximum is taken, and so reset, only right before the load line.
#[test]
fn the_limits_gap_is_stamped_first_in_limits_step_on_the_backstop_clock_and_reset_at_each_line() {
    let t = board_code("app/src/telemetry.rs");
    assert_eq!(t.matches("#[inline(never)]pubfnlimits_step(").count(), 1, "out of line: the symbol every step passes, emu's probe point (gate 588 N1)");
    let body = fn_body(&t, "pubfnlimits_step(");
    assert!(body.starts_with("{letlive=tx.state()!=g7250_safety::tx::ArmState::Disarmed||key.keyed_or_keying();LIMITS_GAP.lock(|g|g.borrow_mut().step(crate::backstop::now_us(),live,LIVE_EDGE_US.load(core::sync::atomic::Ordering::Relaxed)));"), "first in limits_step: {}", &body[..body.len().min(200)]);
    assert_eq!(t.matches("LIMITS_GAP.lock(").count(), 2, "the step and the take only");
    let net = board_code("app/src/net.rs");
    assert_eq!(net.matches("crate::telemetry::take_limits_gap_max_us()").count(), 1);
    assert!(net.contains("server.stats.limits_gap_max_us=crate::telemetry::take_limits_gap_max_us()asu64;load_line(&mutchip,p2,&mutrx,&mutheld,&muthp_rx,&mutsteps,&server.stats);"), "taken right before the line");
    let b = board_code("app/src/backstop.rs");
    assert_eq!(fn_body(&b, "pubfnnow_us()->u32{"), "{letms=COUNTER.load(Relaxed);letus=tim6_us();letwrapped=embassy_stm32::pac::TIM6.sr().read().uif();letagain=COUNTER.load(Relaxed);ifagain!=ms{returnagain.wrapping_mul(1_000).wrapping_add(tim6_us().min(999));}letms=ifwrapped&&us<500{ms.wrapping_add(1)}else{ms};ms.wrapping_mul(1_000).wrapping_add(us.min(999))}", "TIM6's pending update counted (gate 602 N1)");
}

/// Gate on the net-task sections (30 Dec): a management request's handling has tick points
/// (g7250_radio::mgmt::Ctx::tick, before and after the command's work and after its
/// authentication), and the board's tick runs check_ticked whenever armed or keyed.
#[test]
fn management_handling_runs_the_safety_tick_inside_while_armed_or_keyed() {
    let net = board_code("app/src/net.rs");
    assert!(net.contains("letmuttick=||{ifp2.tx.state()!=g7250_safety::tx::ArmState::Disarmed||p2.key.keyed_or_keying(){check_ticked(&mutchip,p2,&mutrx,&muthp_rx,&mutsteps);}};"), "the board's tick: armed or keyed");
    assert_eq!(net.matches("tick:Some(&muttick),").count(), 1, "handed to the request's context");
    let m = code_of(&std::fs::read_to_string(firmware_root().join("crates/radio/src/mgmt.rs")).unwrap());
    assert!(m.contains("Self::tick_point(ctx);let(status,n)=ifmgmt::payload::well_formed(cmd,req.payload){self.execute(src,cmd,&req,ctx,out)}else{(Status::Malformed,0)};Self::tick_point(ctx);"), "around the command");
    assert_eq!(m.matches("Self::tick_point(ctx);").count(), 3, "and after the authentication");
}

/// Gate on the net-task sections (30 Dec): a CH394 reset in normal running is preceded by
/// before_chip_reset (armed or keyed: the disarm to RF gone with the limits every ms, then the
/// session's end), and every return of net::run enters INTERNAL_ERROR net-task-ended first (the
/// safety tick, the limits and the keyed timeout run in the net task only).
#[test]
fn a_chip_reset_unkeys_first_and_every_end_of_the_net_task_is_a_fault() {
    let net = board_code("app/src/net.rs");
    let run = fn_body(&net, "pubasyncfnrun(");
    let returns = run.matches("return;").count();
    assert!(returns >= 11, "run's returns");
    assert_eq!(run.matches("net_task_ends();return;").count(), returns, "every return of run through net_task_ends");
    assert_eq!(run.matches("recover_chip(&mutchip,&mutdhcp_borrowed).await").count(), 2, "the two resets in normal running");
    assert_eq!(run.matches("before_chip_reset(&mutchip,p2).await;if!recover_chip(&mutchip,&mutdhcp_borrowed).await").count(), 2, "each after before_chip_reset");
    let b = fn_body(&net, "asyncfnbefore_chip_reset(");
    assert!(b.contains("p2.disarm_with(g7250_safety::tx::DropReason::LinkDown,chip,since);if!rf_gone_wait(chip,p2,since).await"), "the disarm to RF gone first");
    assert!(b.ends_with("p2.end_for_chip_reset(chip,crate::now_ms());}"), "then the session's end");
    assert_eq!(fn_body(&net, "fnnet_task_ends(){"), "{crate::fault::raise_internal(g7250_safety::fault::internal::NET_TASK);}");
}

/// The 1027 arrival stamp (B10.5, the keyed timeout from the packet's arrival; emu's f82g on
/// 040ac513, 0.7 ms early at KT 100): read_1027 stamps each datagram right after Sn_RX_RSR shows
/// it (rx_pending of socket 1027), never before, and hands that stamp to the key path (p2.cnc),
/// whose last_hp_ms the keyed timeout, the CWX cap and the backstop's HP stamp count from.
#[test]
fn the_1027_stamp_is_taken_after_sn_rx_rsr_shows_the_datagram_f82g() {
    let net = board_code("app/src/net.rs");
    let r = fn_body(&net, "fnread_1027(");
    let order = "if!hp_may_read(chip,p2){break;}if!chip.rx_pending(1<<crate::p2::S1027).is_ok_and(|m|m!=0){break;}lett=crate::now();";
    assert_eq!(r.matches(order).count(), 1, "the stamp right after RSR shows the datagram");
    assert_eq!(r.matches("lett=crate::now();").count(), 1, "one stamp in the read loop");
    assert!(r.contains("p2.cnc(chip,(d.src_ip,d.src_port),g7250_radio::session::CnC::HighPriority,&rx[..d.len],t.as_millis());"), "that stamp to the key path");
    let i = r.find(order).unwrap();
    assert!(r[..i].matches("chip.udp_recv_tail(").count() == 0, "no read before the stamp");
}

/// Gate 601 N1: a management request's context takes `armed` and `p2_session` before its tick
/// points; that is safe because a tick can disarm or unkey but never arm. The arm is only
/// regmap's TX_ARM write (write_tx_arm), reached through the register port on 7250, which
/// check_ticked (1027, the key path, the limits) never reads.
#[test]
fn a_tick_can_disarm_but_never_arm_601() {
    let mut arms = 0;
    for dir in ["crates/radio/src", "crates/safety/src", "board/app/src"] {
        for e in std::fs::read_dir(firmware_root().join(dir)).unwrap() {
            let p = e.unwrap().path();
            if p.extension().is_some_and(|x| x == "rs") {
                let c = code_of(&std::fs::read_to_string(&p).unwrap());
                let prod = c.split("#[cfg(test)]").next().unwrap();
                let n = prod.matches(".write_tx_arm(").count();
                if n > 0 {
                    assert!(p.ends_with("crates/radio/src/regmap.rs"), "{p:?}: an arm outside regmap's TX_ARM write");
                }
                arms += n;
            }
        }
    }
    assert_eq!(arms, 1, "one arm in production code: regmap's TX_ARM");
    let net = board_code("app/src/net.rs");
    let ticked = fn_body(&net, "fncheck_ticked(");
    let read = fn_body(&net, "fnread_1027(");
    for (name, body) in [("check_ticked", ticked), ("read_1027", read)] {
        assert!(!body.contains("S7250") && !body.contains("regport"), "{name} reads no register port");
    }
}

/// Gate's add (2) after emu's time fault (30 Dec): on the M7, CYCCNT may stop in sleep while the
/// core clock is gated. Every span DL1's fail-safe judges (rx.rs dl1_cycles_us) starts and ends
/// inside one EXTI15_10 entry: ExtiEnter's read to ExtiLeave's, and ExtiEnter's to the second
/// service's read (dl1_entry_us). No firmware source sleeps (no WFI, no WFE); the only sleep is
/// embassy's thread-mode executor loop, which cannot run until the handler returns; and every
/// image is checked so (board/check-no-sleep-in-handler.py, from build.sh: every WFI and WFE in
/// the thread-mode executor loop, called from main only). So a radio idling between interrupts
/// cannot latch dl1-cycle-counter.
#[test]
fn every_dl1_span_is_inside_one_handler_entry_with_no_sleep_between() {
    // The spans' ends: ExtiEnter's read, ExtiLeave's and the second service's, all on EXTI_ENTER.
    let w = board_code("app/src/wakes.rs");
    assert!(w.contains("EXTI_ENTER.store(g7250_board::flash::cycles_now(),Relaxed);"), "the span starts at ExtiEnter's read");
    assert!(w.contains("letc=g7250_board::flash::cycles_now().wrapping_sub(EXTI_ENTER.load(Relaxed));"), "and ends at ExtiLeave's");
    let rx = board_code("app/src/rx.rs");
    assert_eq!(fn_body(&rx, "fndl1_entry_us()->u32{"), "{dl1_cycles_us(g7250_board::flash::cycles_now().wrapping_sub(crate::wakes::exti_enter_cycles()))}", "or at the second service's read, in the same entry");
    assert_eq!(rx.matches("dl1_cycles_us(").count(), 3, "the definition and its two spans only");
    assert!(board_code("app/src/net.rs").contains("EXTI15_10=>crate::wakes::ExtiEnter,crate::rx::DrdyHandler,Ch394IntHandler,crate::wakes::ExtiLeave;"), "ExtiEnter first and ExtiLeave last in the one vector");
    // No sleep in any firmware source: the only one is embassy's thread-mode executor.
    for (f, code) in code_lines() {
        let c: String = code.chars().filter(|c| !c.is_whitespace()).collect();
        for s in ["asm::wfi(", "asm::wfe(", "wfi()", "wfe()", "set_sleeponexit(", "SLEEPONEXIT"] {
            assert!(!c.contains(s), "{}: a sleep in firmware code ({s}): it could stop CYCCNT inside a DL1 span", f.display());
        }
    }
    // Every image checked so at build.
    let b = std::fs::read_to_string(firmware_root().join("build.sh")).unwrap();
    assert_eq!(b.matches("python3 board/check-faultmask.py").count(), b.matches("python3 board/check-no-sleep-in-handler.py").count(), "beside each image set's faultmask check");
    assert!(b.contains("python3 board/check-no-sleep-in-handler.py \"$out/g7250-app-a.elf\" \"$out/g7250-app-b.elf\""));
    let c = std::fs::read_to_string(firmware_root().join("board/check-no-sleep-in-handler.py")).unwrap();
    assert!(c.contains("THREAD_RUN = \"embassy_executor::platform::thread::Executor>::run\"") && c.contains("if THREAD_RUN not in f:") && c.contains("if t in run_addrs and THREAD_RUN not in f and THREAD_MAIN not in f:"), "a sleep outside the thread-mode loop, or the loop called from elsewhere, fails the build");
}

/// Gate 596 N1: every built image's flash wait loop is checked against MIN_POLL_CYCLES
/// (board/check-flash-poll.py, from build.sh, the constant read from flash_wait.rs), so the poll
/// count's bound on a stopped cycle counter cannot rest on a poll faster than the constant.
#[test]
fn every_image_s_flash_poll_is_checked_against_min_poll_cycles_596() {
    let b = std::fs::read_to_string(firmware_root().join("build.sh")).unwrap();
    assert!(b.contains("python3 board/check-flash-poll.py crates/safety/src/flash_wait.rs \"$out/g7250-boot.elf\" \"$out/g7250-app-a.elf\" \"$out/g7250-app-b.elf\""));
    let c = std::fs::read_to_string(firmware_root().join("board/check-flash-poll.py")).unwrap();
    assert!(c.contains("pub const MIN_POLL_CYCLES: u32 = (\\d+);"), "the constant read from the source");
    assert!(c.contains("if cycles < min_cycles:"), "and the build failed under it");
}

/// The ADC1 waits (telemetry.rs `wait`: calibration, ready, every conversion) test their
/// condition once more after the bound (g7250_radio::telemetry::bounded_wait, host-tested): a
/// preemption past the bound is not a failed conversion, so EXTI15_10's load cannot mark ADC1
/// failed and leave the limits of Table A3-2 without readings (emu's f82g on 040ac513; gate's A).
/// No other loop in telemetry.rs waits on the clock but the regulator's start-up delay.
#[test]
fn the_adc1_waits_test_once_more_after_their_bound_f82g() {
    let t = board_code("app/src/telemetry.rs");
    assert_eq!(
        fn_body(&t, "fnwait(us:u64,done:implFn()->bool)->bool{"),
        "{lett=crate::now();g7250_radio::telemetry::bounded_wait(||crate::since(t).as_micros(),us,done)}"
    );
    assert_eq!(t.matches("crate::since(").count(), 2, "wait's clock and the regulator's delay");
    assert!(t.contains("whilecrate::since(t).as_micros()<REGULATOR_US{}"), "the regulator's start-up: a delay, no condition");
    assert_eq!(t.matches("!wait(").count(), 3, "calibration, ready and each conversion");
    // Gate's B: each conversion tried CONVERSION_TRIES times, a try that does not end stopped.
    assert_eq!(fn_body(&t, "fnconvert(c:u8)->Option<u16>{"), "{g7250_radio::telemetry::first_of(g7250_radio::telemetry::CONVERSION_TRIES,||convert_once(c))}");
    assert!(fn_body(&t, "fnconvert_once(c:u8)->Option<u16>{").contains("if!wait(CONVERSION_US,||adc.isr().read().eoc()){adc.cr().modify(|w|w.set_adstp(Adstp::STOP));let_=wait(CONVERSION_US,||!adc.cr().read().adstart());returnNone;}"));
    assert_eq!(t.matches("convert(c)").count(), 1, "convert_all's only");
    let r = code_of(&std::fs::read_to_string(firmware_root().join("crates/radio/src/telemetry.rs")).unwrap());
    assert!(r.contains("loop{ifdone(){returntrue;}ifwaited_us()>bound_us{returndone();}}"), "the helper's last test after the bound");
}

/// emu's b609d on 943d0290 (openg7250's go): no wait on a kept SPI6 transfer without its bound.
/// The kept transfer is polled in three places only: the first poll in start_write and in
/// start_read (once, no loop) and wait_kept, whose loop stops it past ddc::dma_overdue; every
/// later wait (finish_write, finish_read, abort_read, and Drop through finish_write) goes through
/// wait_kept. stop_kept drops the future, turns SPI6 and its DMA requests off, raises CS, clears
/// the flags and counts it (spi_dma_stuck).
#[test]
fn every_wait_on_a_kept_spi6_transfer_is_bounded_b609d() {
    let net = board_code("app/src/net.rs");
    assert_eq!(net.matches("self.poll_deferred_once()").count(), 4, "two first polls and poll_bounded's two (its loop's and the one after the bound)");
    let wait = fn_body(&net, "fnwait_kept(&mutself)->Result<(),spi::Error>{");
    assert_eq!(wait, "{matchself.poll_bounded(){Some(r)=>self.close(r),None=>self.stop_kept(),}}");
    let bounded = fn_body(&net, "fnpoll_bounded(&mutself)->Option<Result<(),spi::Error>>{");
    assert_eq!(
        bounded,
        "{loop{ifletSome(r)=self.poll_deferred_once(){returnSome(r);}ifg7250_radio::ddc::dma_overdue(self.kept_at,now_us32(),self.kept_len){returnself.poll_deferred_once();}}}",
        "past the bound, one more poll (a preemption past it is not a stuck transfer)"
    );
    // Keyed 48's (A): the BDMA transfers inside a transaction (dma_in_place, the long write) wait
    // with the same bound; no embassy_futures::block_on is left on SPI6 (emu's b609r).
    let dma = fn_body(&net, "fndma_bounded(&mutself,buf:&'staticmut[u8])->Result<(),spi::Error>{");
    assert_eq!(dma, "{self.kept_at=now_us32();self.kept_len=buf.len();letkept=keep(self.bus.transfer_in_place(buf));self.deferred=Some(kept);matchself.poll_bounded(){Some(r)=>r,None=>self.stop_kept(),}}");
    assert!(!net.contains("block_on("), "no unbounded wait on a BDMA transfer");
    assert_eq!(net.matches("self.dma_bounded(buf)").count(), 2, "dma_in_place and the long write");
    for (f, body) in [
        ("finish_write", "fnfinish_write(&mutself)->Result<(),spi::Error>{"),
        ("finish_read", "fnfinish_read(&mutself,head:&[u8],out:&mut[u8])->Result<(),spi::Error>{"),
        ("abort_read", "fnabort_read(&mutself)->Result<(),spi::Error>{"),
    ] {
        let b = fn_body(&net, body);
        assert!(!b.contains("loop{"), "{f}: no loop of its own");
        assert_eq!(b.matches("self.wait_kept()").count(), 1, "{f} waits through wait_kept");
    }
    // Each keep records its start and length first.
    assert_eq!(net.matches("self.kept_at=now_us32();").count(), 3);
    assert_eq!(net.matches("letkept=keep(").count(), 3);
    let stop = fn_body(&net, "fnstop_kept(&mutself)->Result<(),spi::Error>{");
    for part in [
        "ifletSome(d)=self.deferred.take(){",
        "unsafe{(d.drop)(p)};",
        "embassy_stm32::pac::SPI6.cr1().modify(|w|w.set_spe(false));",
        "w.set_txdmaen(false);w.set_rxdmaen(false);",
        "self.cs.set_high();spi6_clear_errors();SPI_DMA_STUCK.fetch_add(1,core::sync::atomic::Ordering::Relaxed);Err(spi::Error::Overrun)}",
    ] {
        assert!(stop.contains(part), "stop_kept: {part}");
    }
    assert!(net.contains("server.stats.spi_dma_stuck=SPI_DMA_STUCK.load(core::sync::atomic::Ordering::Relaxed)asu64+LEAN_STUCK.load(core::sync::atomic::Ordering::Relaxed)asu64;"));
}

/// Keyed 48's M2' (openg7250's go): DUC's lock is a thread-mode lock, not a critical section, so
/// the push's 1440-byte copy no longer holds DRDY off. That holds only while nothing in an
/// interrupt or another executor reaches DUC: the FIFO is named in p2.rs alone, taken only in
/// duc(), and duc() is p2.rs's own (not pub), so only P2's methods, in the net task, call it.
#[test]
fn the_duc_fifo_is_the_net_tasks_alone_under_a_thread_mode_lock_m2() {
    let p2 = board_code("app/src/p2.rs");
    assert!(p2.contains("staticDUC:Mutex<ThreadModeRawMutex,RefCell<DucFifo<20>>>=Mutex::new(RefCell::new(DucFifo::new()));"));
    assert!(!p2.contains("CriticalSectionRawMutex"), "no critical-section lock left in p2.rs");
    assert_eq!(p2.matches("DUC.lock(").count(), 1, "taken in duc() only");
    assert!(p2.contains("fnduc<R>(f:implFnOnce(&mutDucFifo<20>)->R)->R{DUC.lock(|d|f(&mutd.borrow_mut()))}"), "duc() private to p2.rs");
    assert!(!p2.contains("pubfnduc<") && !p2.contains("pub(crate)fnduc<"));
    // 13 since 0148 (c): margin_wait_tick reads the FIFO's depth for reason 17.
    assert_eq!(p2.matches("duc(|").count(), 13, "the 13 duc() sites, all in P2's methods");
    for f in std::fs::read_dir(firmware_root().join("board/app/src")).unwrap() {
        let f = f.unwrap().path();
        let name = f.file_name().unwrap().to_string_lossy().to_string();
        if name == "p2.rs" || !name.ends_with(".rs") {
            continue;
        }
        let code = board_code(&format!("app/src/{name}"));
        assert!(!code.contains("p2::DUC") && !code.contains("p2::duc("), "{name} reaches DUC");
    }
}

/// Keyed 48's M1 (openg7250's go; [HIS] HIS 80 at f36227a6: an edge while EXTI10 is masked in
/// EXTI_CPUIMR1 sets no pending bit, RM0468 §20.5, Table 144): line 10's IMR1 bit is written only
/// by fpga.rs drdy_irq (rx::start, rx::stop); the one other IMR1 write is Ch394Int::new's, line
/// 13 once at bring-up; no handler on EXTI15_10 writes IMR1. Embassy's EXTI handler is bound
/// nowhere, DrdyHandler serves at most DRDY_SERVES_PER_ENTRY times an entry, and the INT#
/// handler clears line 13's bit alone.
#[test]
fn line_10_is_masked_only_by_rx_start_and_stop_and_no_exti_handler_masks_a_line_m1() {
    let mut imr_files = Vec::new();
    for (f, code) in code_lines() {
        let path = f.to_string_lossy().to_string();
        assert!(!code.contains("exti::InterruptHandler"), "{path}: embassy's EXTI handler is not bound (M1): {code}");
        if code.contains("EXTI.imr(") {
            imr_files.push((path, code.trim().to_string()));
        }
    }
    assert_eq!(imr_files.len(), 2, "{imr_files:?}");
    assert!(imr_files.iter().any(|(p, c)| p.ends_with("board/app/src/fpga.rs") && c == "pac::EXTI.imr(0).modify(|w| w.set_line(DRDY, on));"), "{imr_files:?}");
    assert!(imr_files.iter().any(|(p, c)| p.ends_with("board/app/src/net.rs") && c == "embassy_stm32::pac::EXTI.imr(0).modify(|w| w.set_line(LINE, true));"), "{imr_files:?}");
    let fpga = board_code("app/src/fpga.rs");
    let irq = fn_body(&fpga, "pubfndrdy_irq(&self,on:bool){");
    assert!(irq.contains("pac::EXTI.imr(0).modify(|w|w.set_line(DRDY,on));"));
    let rx = board_code("app/src/rx.rs");
    assert!(!rx.contains("imr("), "rx.rs writes no IMR1 itself");
    assert!(rx.contains(".drdy_irq(true)") && rx.contains(".drdy_irq(false)"), "rx::start and rx::stop");
    let drdy = fn_body(&rx, "unsafefndrdy_entry(permit:&g7250_safety::fpga_gate::BusPermit){");
    assert!(drdy.contains("forkin0..g7250_safety::fpga_gate::DRDY_SERVES_PER_ENTRY{let(serve,clear)=g7250_safety::fpga_gate::drdy_first(bus.drdy_pending(),n!=0);ifk!=0&&serve&&!g7250_safety::fpga_gate::drdy_serve_again(busy,dl1_entry_us()){break;}ifclear{bus.drdy_clear_pending();}if!serve{break;}unsafe{serve_drdy(&bus,n)};crate::wakes::drdy_served();}"), "at most DRDY_SERVES_PER_ENTRY services an entry, the second within DL1's vector cap (judged when a second edge is there), each counted (M3)");
    let net = board_code("app/src/net.rs");
    let int = &net[net.find("implembassy_stm32::interrupt::typelevel::Handler<embassy_stm32::interrupt::typelevel::EXTI15_10>forCh394IntHandler{").expect("the INT# handler")..];
    let int = fn_body(int, "unsafefnon_interrupt(){");
    assert_eq!(int, "{ifg7250_safety::fpga_gate::ch394_int_pending(embassy_stm32::pac::EXTI.pr(0).read().0){embassy_stm32::pac::EXTI.pr(0).write(|w|w.0=g7250_safety::fpga_gate::ch394_int_clear_word());INT_WAKER.wake();}}", "line 13's bit alone, no mask");
    assert!(fn_body(&net, "asyncfnwait_for_low(&mutself){").starts_with("{core::future::poll_fn(|cx|{INT_WAKER.register(cx.waker());ifself.pin.is_low()"), "the waker before the level");
}

/// Keyed 48's M3: every DRDY service counts in drdy_serves_ps, once, right after it, inlined (the
/// DRDY service makes no calls out of it).
#[test]
fn every_drdy_service_counts_in_drdy_serves_ps_m3() {
    let rx = board_code("app/src/rx.rs");
    assert_eq!(rx.matches("serve_drdy(&bus,n)").count(), 1, "one service site");
    assert_eq!(rx.matches("crate::wakes::drdy_served();").count(), 1);
    assert!(rx.contains("unsafe{serve_drdy(&bus,n)};crate::wakes::drdy_served();"));
    let wakes = board_code("app/src/wakes.rs");
    assert!(wakes.contains("#[inline(always)]pubfndrdy_served(){NET[Net::DrdyServesasusize].fetch_add(1,Relaxed);}"));
}

/// Spec 11402423 (gate 383): every return to the safe state with the TX path open writes the
/// three T/R lines before PA10 in a later write, the unexpected stop included. Those returns use
/// only the orders host-tested in safe_state (SAFE_STATE, and RESET_PLAN built from it): the stop
/// and the fault vectors through safe::apply_at_reset (RESET_PLAN's steps in order), every
/// run-time reassert through SAFE_STATE's order, and the unkey through keyseq's ALL_BACK
/// (ae240c9c's test, every unkey entry). No other code writes these pins in another order.
#[test]
fn the_returns_to_the_safe_state_use_only_the_tested_orders_11402423() {
    let safe = board_code("common/src/safe.rs");
    let at_reset = fn_body(&safe, "pubfnapply_at_reset(){");
    assert!(at_reset.contains("reset_step::<0>();reset_step::<1>();reset_step::<2>();reset_step::<3>();reset_step::<4>();reset_step::<5>();reset_step::<6>();reset_step::<7>();"), "RESET_PLAN's steps in order");
    assert!(fn_body(&safe, "fnreset_step<constI:usize>(){").contains("lets=RESET_PLAN[I];"), "each step from RESET_PLAN");
    assert!(fn_body(&safe, "pubfnreassert(){").starts_with("{forrinSAFE_STATE.iter().filter(|r|r.is_safety()){"), "reassert in SAFE_STATE's order");
    let stop = board_code("common/src/stop.rs");
    let others = stop.matches("crate::safe::").count() - stop.matches("crate::safe::apply_at_reset();").count() - stop.matches("crate::safe::us_since_boot_stage()").count();
    assert_eq!(others, 0, "stop.rs moves pins only through apply_at_reset (and reads the boot clock)");
    assert!(stop.contains("crate::safe::apply_at_reset();"));
}

/// emu's T-B11-18 on 07d02618-dd: two DRDY services 173 and 262 us late (rx_late +2) at PCs in
/// console::write_bytes and pump, a whole line copied into the ring in one critical section. The
/// console copies CHUNK (32) bytes per critical section, so an interrupt waits a few us at most.
#[test]
fn the_console_copies_at_most_32_bytes_per_critical_section_t_b11_18() {
    let console = board_code("common/src/console.rs");
    assert!(console.contains("constCHUNK:usize=32;"));
    let w = fn_body(&console, "pubfnwrite_bytes(b:&[u8]){");
    assert!(w.contains("forchunkinb.chunks(CHUNK){cortex_m::interrupt::free(|cs|{letmutr=OUT.borrow(cs).borrow_mut();for&cinchunk{"), "{w}");
    assert_eq!(w.matches("cortex_m::interrupt::free(").count(), 1, "one critical section, per chunk");
}

/// emu's T-B10-55 on 08e38ede (two DRDY services 271.6 and 273.2 us late, 13 edges, at
/// console::pump while the load line printed): pump takes one byte per critical section, and the
/// transmit register is written after the mask ends, never inside it.
#[test]
fn the_console_pump_takes_one_byte_per_critical_section_and_writes_tdr_outside_it_t_b10_55() {
    let console = board_code("common/src/console.rs");
    let p = fn_body(&console, "pubfnpump(){");
    assert_eq!(p.matches("cortex_m::interrupt::free(").count(), 1, "{p}");
    let free = p.find("whileletSome(c)=cortex_m::interrupt::free(|cs|{").expect("one byte per section, in a loop");
    let take = p.find("g7250_safety::console_ring::take_one(r.head,r.len,RING,u.isr().read().txe())?;").expect("the one step");
    let end = p.find("Some(r.buf[i])}){").expect("the section ends with the byte taken");
    let tdr = p.find("u.tdr().write_value(").expect("the TDR write");
    assert!(free < take && take < end && end < tdr, "the take inside the mask, the TDR write after it: {p}");
    assert_eq!(p.matches("u.tdr()").count(), 1);
    assert!(!p.contains("whiler.len"), "no loop inside the mask");
}

/// Gate's (h1) on emu's unkey 399 (T-A3-81, f3857a77): every writer of chain A's frame, and its
/// guard against a write under RF. main.rs has three: the key sequence's BiasAndChainA step (a key
/// only, refused while an unkey waits: BoardRf::key), the unkey's T/R step (after RF gone), and
/// BoardRf::relay_state (the relays' frame), whose one caller KeyPath::sync_relays writes nothing
/// while the unkey waits for RF gone; rf_path.rs (RF_PATH_TEST) is the measurement build's alone.
/// PA10 is written only through safe.rs's lists (the key and unkey steps, the safe state).
#[test]
fn every_chain_a_writer_is_the_key_step_the_unkey_s_t_r_step_or_the_relays_frame_guarded_t_a3_81_399() {
    let main = board_code("app/src/main.rs");
    assert_eq!(main.matches("spi1::shift_then(").count(), 3, "three chain A writes in main.rs");
    let key_step = fn_body(&main, "fnkey_step(&mutself,s:g7250_safety::keyseq::KeyStep)->bool{");
    assert_eq!(key_step.matches("spi1::shift_then(").count(), 1, "the BiasAndChainA step");
    let unkey_step = fn_body(&main, "fnunkey_step(&mutself,s:g7250_safety::keyseq::UnkeyStep){");
    assert_eq!(unkey_step.matches("spi1::shift_then(").count(), 1, "the T/R step");
    assert!(unkey_step.contains("ifs==UnkeyStep::TrBiasChainABack&&KEYED_BUSES.swap(false,"), "only at the T/R step");
    let relay = fn_body(&main, "fnrelay_state(&mutself,state:g7250_safety::relays::PathState){");
    assert_eq!(relay.matches("spi1::shift_then(").count(), 1, "the relays' frame");
    assert!(fn_body(&main, "fnkey(&mutself,permit:&KeyPermit<'_>)->bool{").contains("ifunkey_run(|u|u.pending()||u.rf_off_owed()){returnfalse;}"), "no key while an unkey waits");
    // The relays' frame: one caller, which writes nothing while the unkey waits for RF gone.
    let kp = code_of(&std::fs::read_to_string(firmware_root().join("crates/safety/src/keypath.rs")).unwrap());
    let sync = fn_body(&kp, "fnsync_relays(&mutself,rf:&mutimplKeyer){");
    assert!(sync.starts_with("{ifrf.unkey_pending(){return;}"), "{sync}");
    let code_only = kp.split("modtests{").next().unwrap();
    assert_eq!(code_only.matches("rf.relay_state(").count(), 1, "relay_state from sync_relays only");
    // rf_path.rs: the measurement build's RF_PATH_TEST only.
    let rf = std::fs::read_to_string(firmware_root().join("board/app/src/rf_path.rs")).unwrap();
    assert!(main.contains("#[cfg(feature=\"measurement\")]modrf_path;"), "rf_path only in a measurement build");
    assert!(rf.contains("spi1::shift_then("));
}



/// Gate on T-A3-76 (emu on 0b86cc4f: RF gone and the relay command 1.25 to 2.36 ms past t_rf_off
/// in 140 of 1005 unkeys, against A3.10's t_step, 0153 (a)): the safety tick is a part of every
/// check of 1027, so of every check point the pass has (after each 1029 datagram and each DDC0
/// slot too, not only at a check's start); and the net task's sleep wakes at once for an RF-gone
/// time that passed unjudged in the pass's tail (it was dropped as past, and the task slept to the
/// next status packet or 2 ms tick).
#[test]
fn the_safety_tick_runs_at_each_check_s_start_and_after_each_1029_datagram_and_a_past_unjudged_rf_gone_time_wakes_the_net_task_at_once_t_a3_76() {
    let net = board_code("app/src/net.rs");
    assert_eq!(
        fn_body(&net, "fncheck_ticked("),
        "{leta=read_1027(chip,p2,rx,hp_rx,steps);lett=crate::now();if!p2.safety_tick_due(t.as_micros()){returna;}p2.tick_key(chip,crate::now_ms());step(steps,g7250_radio::mgmt::STEP_TICK_KEY,t);letb=read_1027(chip,p2,rx,hp_rx,steps);lett=crate::now();p2.tick_limits(chip,crate::now_ms());step(steps,g7250_radio::mgmt::STEP_TICK_LIMITS,t);letc=read_1027(chip,p2,rx,hp_rx,steps);a|b|c}",
        "a tick point: the check, then the tick once due"
    );
    // Tick points at a check's start and after each 1029 datagram only (the due test at every
    // check of 1027 cost DDC0's share at 192 kS/s: emu's T-B10-56 and -57 on f43176d2).
    assert_eq!(net.matches("check_ticked(").count(), 5, "its definition, read_hp_drained's start, after each 1029 datagram, a reply's 1 ms wait past the RF-gone time, and a management request's tick points (Ctx::tick)");
    let drained = fn_body(&net, "fnread_hp_drained(");
    assert_eq!(drained.matches("check_ticked(").count(), 2);
    assert!(drained.contains("any=true;last=check_ticked(chip,p2,rx,hp_rx,steps);any|=last;"), "after each 1029 datagram");
    assert!(!fn_body(&net, "fnread_1027(").contains("tick_key"), "the plain check has no tick of its own");
    // The sleep: a past, unjudged RF-gone time wakes at once (session::safety_wake_us, host-tested).
    assert!(net.contains("letwake=sleep_bound(p2,wake);"), "the sleep's RF-gone wake (session::sleep_bound_us)");
    assert!(!net.contains("unkey_gone_due_us().filter("), "not the filter that dropped a past time");
    let p2 = board_code("app/src/p2.rs");
    assert_eq!(fn_body(&p2, "pubfnsleep_bound_us(&self,due_us:u64,now_us:u64)->u64{"), "{g7250_radio::session::sleep_bound_us(due_us,now_us,self.safety_tick_us,crate::unkey_gone_due_us(),crate::key_due_us())}");
}

/// emu's T-A3-76 on 987f7d80: the two longest of 211 unkeys fell in the DHCP renewal's borrow of
/// socket 7, whose 2 ms sleep took no RF-gone wake. The net task's loop sleeps take sleep_bound
/// (the RF-gone time and a key's settle end; session::sleep_bound_us, host-tested): the main
/// sleep, the DHCP borrow's, a management reply's 1 ms wait for its events (T-A1-38; gate 531 N1:
/// the sleep bounded, the rest of the 1 ms with checks, the first of which ticks) and the receive
/// error pause.
#[test]
fn the_net_task_s_main_dhcp_borrow_and_receive_error_sleeps_end_by_the_rf_gone_time_t_a3_76() {
    let net = board_code("app/src/net.rs");
    assert!(net.contains("fnsleep_bound(p2:&crate::p2::P2,due:Instant)->Instant{Instant::from_micros(p2.sleep_bound_us(due.as_micros(),crate::now().as_micros()))}"), "the helper");
    assert_eq!(net.matches("sleep_bound(p2,").count(), 4, "four sleeps take it");
    // A reply's 1 ms wait for its events: the sleep bounded, the rest with checks (gate 531 N1).
    assert!(net.contains("}else{letuntil=crate::now()+Duration::from_millis(1);Timer::at(sleep_bound(p2,until)).await;whilecrate::now()<until{check_ticked(&mutchip,p2,&mutrx,&muthp_rx,&mutsteps);}}p2.flush_before_reply("), "the reply's 1 ms wait");
    // The DHCP borrow's sleep: its deadline through the bound before its select.
    let d = net.find("letdue=crate::now()+embassy_time::Duration::from_millis(2);").expect("the DHCP borrow's sleep");
    let tail = &net[d..d + net[d..].find(".await;").unwrap()];
    assert!(tail.contains("letdue=sleep_bound(p2,due);") && tail.contains("Timer::at(due)"), "the DHCP borrow's sleep: {tail}");
    // The receive error pause.
    assert!(net.contains("Timer::at(sleep_bound(p2,crate::now()+Duration::from_millis(ms))).await;"), "the receive error pause");
    assert!(!net.contains("crate::after_ms(ms).await;") && !net.contains("crate::after_ms(1).await;}p2.flush_before_reply("), "not the plain sleeps");
    let main_rs = board_code("app/src/main.rs");
    assert!(main_rs.contains("pubfnkey_due_us()->Option<u64>{cortex_m::interrupt::free(|cs|KEY_RUN.borrow(cs).get().settle_end_us())}"), "the settle end in us");
}

/// Gate on the scoped permit (fpga_gate::with_permit, for the DRDY interrupt): the permit is lent
/// for the call only (its closure takes any lifetime), stays sealed (no Clone or Copy, its
/// `_sealed` field private, made only inside fpga_gate), its static private to fpga_gate; in the
/// emulator DDC0 build the identity is read inside the call at every call by a volatile read; the
/// DRDY handler takes the permit only so, its body in drdy_entry; every other path still takes
/// fpga_gate::permit, whose meaning is unchanged (CLEARED None in a release).
#[test]
fn the_drdy_interrupt_borrows_the_bus_permit_for_its_call_only_and_the_identity_is_read_each_call() {
    let gate = std::fs::read_to_string(firmware_root().join("crates/safety/src/fpga_gate.rs")).unwrap();
    let gate = code_of(&gate);
    let w = fn_body(&gate, "pubfnwith_permit<R>(f:implFnOnce(&BusPermit)->R)->Option<R>{");
    assert_eq!(w, "{letp=BUILD_PERMIT_VALUE.as_ref()?;#[cfg(feature=\"emulator-fpga-bus\")]{if!emulator_open(identity_word,&CLOSED){returnNone;}}Some(f(p))}", "the identity read inside the call, every call; the borrow the closure's");
    assert!(gate.contains("staticBUILD_PERMIT_VALUE:Option<BusPermit>=matchBUILD_PERMIT{") && !gate.contains("pubstaticBUILD_PERMIT_VALUE"), "the permit's static private to fpga_gate");
    assert_eq!(gate.matches("BUILD_PERMIT_VALUE").count(), 2, "declared, and read in with_permit only");
    let decl = gate.find("pubstructBusPermit{").expect("BusPermit");
    assert!(gate[..decl].ends_with("#[derive(Debug)]"), "BusPermit derives Debug only: no Clone, no Copy");
    assert!(!gate.contains("CloneforBusPermit") && !gate.contains("CopyforBusPermit"), "no Clone or Copy by hand either");
    assert!(gate[decl..].starts_with("pubstructBusPermit{pubparams:BusParams,pubwaits:BusWaits,_sealed:(),}"), "sealed: a private field");
    assert_eq!(fn_body(&gate, "fnemulator_open(read_identity:implFnOnce()->u32,closed:&ClosedReport)->bool{"), "{ifcrate::emu_keys::may_key(read_identity()){true}else{closed.closed.store(true,core::sync::atomic::Ordering::Relaxed);false}}");
    assert!(gate.contains("fnidentity_word()->u32{unsafe{core::ptr::read_volatile(crate::emu_keys::IDENTITY_ADDRas*constu32)}}"), "a volatile read at every call: not hoisted or merged across entries");
    let rx = board_code("app/src/rx.rs");
    let h = fn_body(&rx, "unsafefnon_interrupt(){");
    assert_eq!(h, "{ifg7250_safety::fpga_gate::with_permit(|permit|unsafe{drdy_entry(permit)}).is_none(){embassy_stm32::pac::EXTI.pr(0).write(|w|w.set_line(crate::fpga::DRDY,true));}}", "DrdyHandler: the permit lent to drdy_entry, else line 10 cleared without the bus");
    assert!(fn_body(&rx, "unsafefndrdy_entry(permit:&g7250_safety::fpga_gate::BusPermit){").starts_with("{letbus=crate::fpga::Bus::attach(permit);"));
    assert_eq!(rx.matches("drdy_entry(").count(), 2, "declared and called by DrdyHandler only");
    for (f, code) in code_lines() {
        if code.contains("with_permit(") {
            let path = f.to_string_lossy().to_string();
            assert!(path.ends_with("board/app/src/rx.rs") || path.ends_with("crates/safety/src/fpga_gate.rs"), "{path}: with_permit is the DRDY interrupt's alone: {code}");
        }
    }
}

