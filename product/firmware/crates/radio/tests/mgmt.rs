// SPDX-License-Identifier: MIT
//! Radio end of the management channel, step 2 (A1.4, A1.10, Annex M).
mod common;

use g7250_proto::mgmt::{self, payload::Identify, Command, Status};
use g7250_proto::mgmt::payload::Package;
use g7250_radio::mgmt::{Ctx, Effect, Reason, Server, Updater, FIRST_SECRET_WINDOW_MS};

/// A model of the update side: counts blocks, verifies once complete.
#[derive(Default)]
struct Model {
    began: bool,
    received: u32,
    count: u32,
    verified: bool,
    activated: bool,
    fail_writes: bool,
    trial: bool,
    /// The next block finds the store full (64, once).
    full: bool,
    room: bool,
    /// UPDATE_ABORTs passed on to the stager (whose first abort starts the 10-minute rule).
    aborts: u32,
}

impl Updater for Model {
    fn begin(&mut self, foreign: bool, _d: bool, pkg: &Package, _: u64) -> Result<u32, Status> {
        if self.trial {
            return Err(Status::UpdateInProgress);
        }
        if foreign {
            return Err(Status::NotSupported);
        }
        if pkg.target_slot == 1 {
            return Err(Status::RunningSlot); // running in slot A
        }
        self.began = true;
        self.count = pkg.length.div_ceil(512);
        self.received = 0;
        Ok(self.count)
    }
    fn block(&mut self, n: u32, crc_ok: bool, _: &[u8], _: u64) -> Result<u32, Status> {
        if !crc_ok {
            return Err(Status::BadBlockCrc);
        }
        if n != self.received {
            return Err(Status::BlockOutOfOrder);
        }
        if core::mem::take(&mut self.full) {
            self.room = true;
            return Err(Status::RoomMade);
        }
        if self.fail_writes {
            self.received = 0;
            return Err(Status::VerificationFailed);
        }
        self.received += 1;
        Ok(self.received)
    }
    fn verify(&mut self, _: u64) -> Result<[u8; 32], Status> {
        if self.received != self.count {
            return Err(Status::VerificationFailed);
        }
        self.verified = true;
        Ok([0x5A; 32])
    }
    fn room_made(&mut self) -> bool {
        core::mem::take(&mut self.room)
    }
    fn verify_note(&self) -> (u8, u32, Option<&'static str>) {
        (2, 0x0001_0002, (!self.verified).then_some("missing-blocks"))
    }
    fn activate(&mut self, _: u64) -> Result<(), Status> {
        if !self.verified {
            return Err(Status::VerificationFailed);
        }
        self.activated = true;
        Ok(())
    }
    fn abort(&mut self, _: u64) -> bool {
        self.aborts += 1;
        self.received = 0;
        self.count = 0;
        self.verified = false;
        true
    }
    fn status(&self) -> (u8, u32, u32) {
        (if self.verified { 2 } else if self.began { 1 } else { 0 }, self.received, self.count)
    }
    fn rollback(&mut self, _: u64) -> Result<g7250_radio::mgmt::Rollback, Status> {
        if self.trial || self.began {
            return Err(Status::UpdateInProgress);
        }
        Ok(g7250_radio::mgmt::Rollback { from: (1, 0x0001_0002), to: (2, 0x0001_0001) })
    }
    fn in_progress(&self) -> bool {
        self.began || self.trial
    }
    fn begun(&self) -> bool {
        self.began
    }
}

const OWN: [u8; 4] = [192, 168, 1, 20];
const MASK: [u8; 4] = [255, 255, 255, 0];
const HOST: ([u8; 4], u16) = ([192, 168, 1, 5], 50000);

struct World {
    id: Identify<'static>,
    n: u8,
    secret: Option<[u8; 32]>,
    p2: bool,
    armed: bool,
    c3_lost: bool,
    prx2_candidates: bool,
    up: Model,
    /// The stored configuration (Table M-3 TLVs).
    config: Vec<u8>,
    /// The radio's own address in use.
    own: [u8; 4],
    /// Header flags of the last reply.
    flags: u8,
    /// The RNG fails (no challenge can be made).
    rng_fails: bool,
    /// The board's GET_SENSORS_RAW reply (0098).
    sensors_raw: Vec<u8>,
    /// RF_PATH_TEST (0125): the board drives the outputs, and what it did (`None`: back to safe).
    #[cfg_attr(not(feature = "measurement"), allow(dead_code))]
    rf_on: bool,
    #[cfg_attr(not(feature = "measurement"), allow(dead_code))]
    rf_log: Vec<Option<(u8, bool)>>,
    /// The ATU latch values of each 5-byte RF_PATH_TEST (0127): PD13, PG2, PG5.
    #[cfg_attr(not(feature = "measurement"), allow(dead_code))]
    rf_latches: Vec<[u8; 3]>,
    /// SAFETY_STATE 1, a fault holds (6e087db: RF_PATH_TEST 48).
    #[cfg_attr(not(feature = "measurement"), allow(dead_code))]
    in_fault: bool,
}

impl World {
    fn new() -> Self {
        World { id: Identify { model: b"G7250", mac: [2, 0, 0, 0, 0x72, 0x50], versions: [1, 0, 44, 1, 1], active_level: 1, ..Default::default() }, n: 0, secret: None, p2: false, armed: false, c3_lost: false, prx2_candidates: false, up: Model::default(), config: vec![1, 1, 0], own: OWN, flags: 0, rng_fails: false, sensors_raw: Vec::new(), rf_on: false, rf_log: Vec::new(), rf_latches: Vec::new(), in_fault: false }
    }
    fn call(&mut self, srv: &mut Server, src: ([u8; 4], u16), d: &[u8], now: u64) -> Option<(u32, Status, Vec<u8>)> {
        let mut n = self.n;
        let fails = self.rng_fails;
        let mut rng = |c: &mut [u8; 16]| {
            n = n.wrapping_add(1);
            *c = [n; 16];
            !fails
        };
        #[cfg(feature = "measurement")]
        struct Board<'b>(&'b mut Vec<Option<(u8, bool)>>, u64, &'b mut Vec<[u8; 3]>);
        #[cfg(feature = "measurement")]
        impl g7250_radio::rf_path_test::Outputs for Board<'_> {
            fn set(&mut self, frame: u8, tx: bool, latches: Option<[u8; 3]>) -> u64 {
                self.0.push(Some((frame, tx)));
                self.2.extend(latches);
                self.1 * 1000 + 7
            }
            fn safe(&mut self) -> u64 {
                self.0.push(None);
                self.1 * 1000 + 9
            }
        }
        #[cfg(feature = "measurement")]
        let mut board = Board(&mut self.rf_log, now, &mut self.rf_latches);
        let mut ctx = Ctx {
            own_ip: self.own,
            own_mask: MASK,
            config: &self.config,
            secret: self.secret.as_ref(),
            p2_session: self.p2,
            armed: self.armed,
            c3_lost: self.c3_lost,
            prx2_candidates: self.prx2_candidates,
            sensors_raw: &self.sensors_raw,
            #[cfg(feature = "measurement")]
            rf_path: if self.rf_on { Some(&mut board) } else { None },
            #[cfg(feature = "measurement")]
            in_fault: self.in_fault,
            ..common::ctx(now, &self.id, &mut rng, &mut self.up)
        };
        let mut out = [0u8; mgmt::MAX_REPLY];
        let mut flags = 0;
        let r = srv.handle(src, d, &mut ctx, &mut out).map(|len| {
            let p = mgmt::parse_reply(&out[..len]).unwrap();
            flags = p.header.flags;
            (p.header.request_id, p.status.unwrap(), p.payload.to_vec())
        });
        self.n = n;
        self.flags = flags;
        r
    }
}

fn req(id: u32, cmd: Command, payload: &[u8]) -> Vec<u8> {
    let mut b = [0u8; 1000];
    let n = mgmt::build_request(&mut b, id, cmd, payload, None).unwrap();
    b[..n].to_vec()
}

/// Gate on the net-task sections (30 Dec): a request's handling has tick points (Ctx::tick)
/// before and after the command's work, so the board's safety tick (net.rs check_ticked, while
/// armed or keyed) runs inside it; without a tick (None) handling is as before.
#[test]
fn a_request_is_handled_with_tick_points_around_the_command_net_task_sections() {
    let id = Identify { model: b"G7250", mac: [2, 0, 0, 0, 0x72, 0x50], versions: [1, 0, 44, 1, 1], active_level: 1, ..Default::default() };
    let mut rng = |c: &mut [u8; 16]| {
        *c = [7; 16];
        true
    };
    let mut up = Model::default();
    let mut ticks = 0u32;
    let mut tick = || ticks += 1;
    let mut s = Server::new();
    let mut out = [0u8; mgmt::MAX_REPLY];
    {
        let mut ctx = Ctx { tick: Some(&mut tick), ..common::ctx(0, &id, &mut rng, &mut up) };
        assert!(s.handle(([192, 168, 1, 10], 4000), &req(5, Command::GetConfig, &[]), &mut ctx, &mut out).is_some(), "answered");
    }
    assert!(ticks >= 2, "tick points before and after the command: {ticks}");
    // The same request without a tick: the same reply.
    let mut s2 = Server::new();
    let mut out2 = [0u8; mgmt::MAX_REPLY];
    let mut rng2 = |c: &mut [u8; 16]| {
        *c = [7; 16];
        true
    };
    let mut up2 = Model::default();
    let mut ctx = common::ctx(0, &id, &mut rng2, &mut up2);
    let n = s2.handle(([192, 168, 1, 10], 4000), &req(5, Command::GetConfig, &[]), &mut ctx, &mut out2).unwrap();
    assert_eq!(out2[..n], out[..n], "the tick changes nothing in the reply");
}

#[test]
fn while_link_local_management_is_taken_from_any_source_0111() {
    // 0111 item 3: while the radio uses a link-local address, a host on its link with a
    // routable address (a direct cable, the emulator's 10.99.0.20) reaches every management
    // command, as Set IP (B3.9); a broadcast source still gets nothing.
    let mut s = Server::new();
    let mut w = World::new();
    w.own = [169, 254, 7, 9];
    assert!(w.call(&mut s, ([10, 99, 0, 20], 4000), &req(2, Command::GetConfig, &[]), 0).is_some(), "link-local: answered");
    assert!(w.call(&mut s, ([169, 254, 7, 255], 4000), &req(3, Command::GetConfig, &[]), 0).is_none(), "a broadcast source: no reply");
    // With a leased or static address again, another subnet gets nothing (item 2).
    w.own = OWN;
    assert!(w.call(&mut s, ([10, 99, 0, 20], 4000), &req(4, Command::GetConfig, &[]), 0).is_none());
}

#[test]
fn identify_from_anywhere_reads_from_own_subnet_only() {
    let mut s = Server::new();
    let mut w = World::new();
    let (id, st, p) = w.call(&mut s, HOST, &req(7, Command::Identify, &[]), 0).unwrap();
    assert_eq!((id, st), (7, Status::Ok));
    let i = Identify::decode(&p).unwrap();
    assert_eq!((i.model, i.mac), (&b"G7250"[..], [2, 0, 0, 0, 0x72, 0x50]));
    // IDENTIFY from another subnet: answered (A1.5, A1.10).
    assert!(w.call(&mut s, ([10, 0, 0, 9], 4000), &req(1, Command::Identify, &[]), 0).is_some());
    // Other reads from another subnet, and anything from a broadcast source: no reply.
    assert!(w.call(&mut s, ([10, 0, 0, 9], 4000), &req(2, Command::GetConfig, &[]), 0).is_none());
    assert!(w.call(&mut s, ([192, 168, 1, 255], 4000), &req(3, Command::Identify, &[]), 0).is_none());
    assert!(s.stats.mgmt_dropped_source >= 2);
}

#[test]
fn reads_return_their_payloads() {
    let mut s = Server::new();
    let mut w = World::new();
    let c = mgmt::payload::Config::decode(&w.call(&mut s, HOST, &req(1, Command::GetConfig, &[]), 0).unwrap().2).unwrap();
    assert_eq!(c.address_mode, Some(0));
    assert_eq!(w.call(&mut s, HOST, &req(2, Command::GetCalibration, &[]), 0).unwrap().2.len(), 37);
    let st = w.call(&mut s, HOST, &req(3, Command::GetStats, &[]), 0).unwrap();
    let names: Vec<_> = mgmt::payload::stats(&st.2).map(|e| e.unwrap().0.to_vec()).collect();
    assert!(names.contains(&b"mgmt_requests".to_vec()));
    // Not built yet: answered with 56; framing errors with their codes.
    assert_eq!(w.call(&mut s, HOST, &req(4, Command::ReadLog, &[0, 0, 0, 0]), 0).unwrap().1, Status::Ok);
    assert_eq!(w.call(&mut s, HOST, &req(6, Command::ReadLog, &[]), 0).unwrap().1, Status::Malformed);
    let mut bad = req(5, Command::Identify, &[]);
    bad[4] = 9;
    assert_eq!(w.call(&mut s, HOST, &bad, 0).unwrap().1, Status::UnsupportedVersion);
}

#[test]
fn repeat_is_answered_from_the_cache() {
    let mut s = Server::new();
    let mut w = World::new();
    let a = w.call(&mut s, HOST, &req(9, Command::GetChallenge, &[]), 0).unwrap();
    // Same id, command and payload within 5 s: the same challenge comes back, not a new one.
    let b = w.call(&mut s, HOST, &req(9, Command::GetChallenge, &[]), 1000).unwrap();
    assert_eq!(a.2, b.2);
    assert_eq!(s.stats.mgmt_repeats, 1);
    // After 5 s, or with a new id, it is executed again.
    let c = w.call(&mut s, HOST, &req(9, Command::GetChallenge, &[]), 6000).unwrap();
    assert_ne!(a.2, c.2);
    let d = w.call(&mut s, HOST, &req(10, Command::GetChallenge, &[]), 6000).unwrap();
    assert_ne!(c.2, d.2);
}

#[test]
fn a_step_back_in_time_panics_nowhere_in_the_server_t_a1_85() {
    // T-A1-85 (3f4508ed): a time that steps back must not overflow any of the server's windows
    // (the repeat cache, the challenge, the auth-fail window). Each then reads as within its
    // window, which is the stricter reading.
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    let a = w.call(&mut s, HOST, &req(9, Command::GetChallenge, &[]), 10_000).unwrap();
    let b = w.call(&mut s, HOST, &req(9, Command::GetChallenge, &[]), 9_000).unwrap();
    assert_eq!(a.2, b.2, "the repeat cache: now < then is a repeat");
    // The challenge, taken at a time before it was given: still fresh.
    let ch: [u8; 16] = w.call(&mut s, HOST, &req(20, Command::GetChallenge, &[]), 10_000).unwrap().2.try_into().unwrap();
    let mut buf = [0u8; 1000];
    let n = mgmt::build_request(&mut buf, 21, Command::EndWriteSession, &[], Some((&[7; 32], &ch))).unwrap();
    assert_eq!(w.call(&mut s, HOST, &buf[..n], 9_500).unwrap().1, Status::Ok);
    // Failures, the later ones at earlier times: counted in the window, the fifth gives 34.
    for (i, t) in [20_000u64, 19_000, 18_000, 17_000, 16_000].into_iter().enumerate() {
        let n = mgmt::build_request(&mut buf, 100 + i as u32, Command::SetConfig, &[], Some((&[1; 32], &[2; 16]))).unwrap();
        assert_eq!(w.call(&mut s, HOST, &buf[..n], t).unwrap().1, Status::AuthFailed, "failure {i} at {t}");
    }
    assert_eq!(w.call(&mut s, HOST, &req(200, Command::GetChallenge, &[]), 15_000).unwrap().1, Status::RateLimited);
}

#[test]
fn five_failures_within_10_s_give_34_to_that_address_alone_until_10_s_without_a_failure_t_a1_44() {
    // A1.10 "Authentication-failure limit and status 34": after 5 failures (33) from one source
    // IP address within 10 s, its authenticated requests and GET_CHALLENGE get 34 and are not
    // executed, until 10 s have passed without a failure from it. Other addresses and the
    // unauthenticated reads are not limited.
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    let mut buf = [0u8; 1000];
    let other = ([192, 168, 1, 6], 50000);
    let mut id = 100u32;
    let mut fail = |s: &mut Server, w: &mut World, src, t: u64| {
        id += 1;
        let n = mgmt::build_request(&mut buf, id, Command::SetConfig, &[], Some((&[1; 32], &[2; 16]))).unwrap();
        w.call(s, src, &buf[..n], t).unwrap().1
    };
    // Five failures 3 s apart: never five within 10 s, so no 34.
    for t in [0u64, 3000, 6000, 9000, 12_000] {
        assert_eq!(fail(&mut s, &mut w, HOST, t), Status::AuthFailed, "failure at {t}");
    }
    assert_eq!(w.call(&mut s, HOST, &req(1, Command::GetChallenge, &[]), 12_100).unwrap().1, Status::Ok, "five failures over 12 s");
    // Five within 10 s (the last at 40.4 s): 34 for GET_CHALLENGE and an authenticated request.
    for t in [40_000u64, 40_100, 40_200, 40_300, 40_400] {
        assert_eq!(fail(&mut s, &mut w, HOST, t), Status::AuthFailed, "failure at {t}");
    }
    let failures = s.stats.mgmt_auth_failures;
    assert_eq!(w.call(&mut s, HOST, &req(2, Command::GetChallenge, &[]), 40_500).unwrap().1, Status::RateLimited);
    assert_eq!(fail(&mut s, &mut w, HOST, 40_600), Status::RateLimited, "an authenticated request: 34, not 33");
    assert_eq!(s.stats.mgmt_auth_failures, failures, "a 34 is no new failure");
    assert!(s.take_effects().is_empty(), "not executed");
    // That address only, and only its authenticated requests and challenges.
    assert_eq!(w.call(&mut s, other, &req(3, Command::GetChallenge, &[]), 40_700).unwrap().1, Status::Ok, "another address");
    assert_eq!(w.call(&mut s, HOST, &req(4, Command::Identify, &[]), 40_800).unwrap().1, Status::Ok, "a read");
    // Until 10 s without a failure: still 34 just before, a challenge again at 50.4 s.
    assert_eq!(w.call(&mut s, HOST, &req(5, Command::GetChallenge, &[]), 50_399).unwrap().1, Status::RateLimited);
    assert_eq!(w.call(&mut s, HOST, &req(6, Command::GetChallenge, &[]), 50_400).unwrap().1, Status::Ok);
    // One failure after the limit ends does not bring it back, and a good request runs.
    assert_eq!(fail(&mut s, &mut w, HOST, 50_500), Status::AuthFailed);
    assert_eq!(authed(&mut w, &mut s, HOST, 7, Command::EndWriteSession, &[], 50_600).0, Status::Ok);
}

#[test]
fn a_cycling_address_flood_cannot_lift_a_held_34_and_untracked_failures_share_one_34_until_10_s_without_one_spec_2faf8fb8() {
    // A1.10 (spec 2faf8fb8): at least 16 tracked addresses; one under 34 is never evicted while
    // its 34 holds; failures from untracked addresses, while no entry is free, count in one
    // shared entry: 5 within 10 s put every untracked address under 34 until 10 s pass without
    // an untracked failure.
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    let mut buf = [0u8; 1000];
    let mut id = 100u32;
    let mut fail = |s: &mut Server, w: &mut World, src, t: u64| {
        id += 1;
        let n = mgmt::build_request(&mut buf, id, Command::SetConfig, &[], Some((&[1; 32], &[2; 16]))).unwrap();
        w.call(s, src, &buf[..n], t).unwrap().1
    };
    let flood = |k: u8| ([192, 168, 1, 100 + k], 40000);
    // HOST under 34 from its fifth failure at 0.4 s.
    for t in [0u64, 100, 200, 300, 400] {
        assert_eq!(fail(&mut s, &mut w, HOST, t), Status::AuthFailed);
    }
    // A flood of 40 addresses, one failure each, 50 ms apart: the first 15 take the free
    // entries (16 with HOST's), the next 5 count in the shared entry, its fifth (at 1.95 s)
    // puts every untracked address under 34, so the rest get 34, no 33.
    for k in 0..40u8 {
        let t = 1000 + 50 * k as u64;
        let want = if k < 20 { Status::AuthFailed } else { Status::RateLimited };
        assert_eq!(fail(&mut s, &mut w, flood(k), t), want, "flood address {k} at {t}");
    }
    assert_eq!(s.stats.mgmt_auth_failures, 5 + 20, "the 34s are no failures");
    // A tracked flood address with one failure is not limited; an untracked one is, also one
    // that never failed.
    assert_eq!(w.call(&mut s, flood(0), &req(1, Command::GetChallenge, &[]), 3000).unwrap().1, Status::Ok, "tracked, one failure");
    assert_eq!(w.call(&mut s, flood(30), &req(2, Command::GetChallenge, &[]), 3000).unwrap().1, Status::RateLimited, "untracked");
    let new = ([192, 168, 1, 250], 40000);
    assert_eq!(w.call(&mut s, new, &req(3, Command::GetChallenge, &[]), 3100).unwrap().1, Status::RateLimited, "untracked, never failed");
    // The flood did not lift HOST's 34: it holds until 10 s after HOST's last failure.
    assert_eq!(w.call(&mut s, HOST, &req(4, Command::GetChallenge, &[]), 10_399).unwrap().1, Status::RateLimited, "HOST's 34 held");
    assert_eq!(w.call(&mut s, HOST, &req(5, Command::GetChallenge, &[]), 10_400).unwrap().1, Status::Ok, "HOST's 34 ends");
    // The shared 34 ends 10 s after the last untracked failure (1.95 s).
    assert_eq!(w.call(&mut s, new, &req(6, Command::GetChallenge, &[]), 11_949).unwrap().1, Status::RateLimited, "shared 34 held");
    assert_eq!(w.call(&mut s, new, &req(7, Command::GetChallenge, &[]), 11_950).unwrap().1, Status::Ok, "shared 34 ends");
    assert_eq!(w.call(&mut s, flood(30), &req(8, Command::GetChallenge, &[]), 11_960).unwrap().1, Status::Ok, "for every untracked address");
}

#[test]
fn an_address_taking_a_quiet_entry_starts_with_its_own_count_not_the_shared_one_spec_2faf8fb8() {
    // fw-m2's F1/T1 on 6aa6e5e8 (0135: a tracked address keeps its own count): 16 addresses fill
    // the table, 4 untracked failures go to the shared entry; when an entry has had no failure for
    // 10 s a new address takes it with no failures, so one failure of its own is no 34 (it would
    // be with the shared four counted again); its fifth within 10 s is.
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    let mut buf = [0u8; 1000];
    let mut id = 100u32;
    let mut fail = |s: &mut Server, w: &mut World, src, t: u64| {
        id += 1;
        let n = mgmt::build_request(&mut buf, id, Command::SetConfig, &[], Some((&[1; 32], &[2; 16]))).unwrap();
        w.call(s, src, &buf[..n], t).unwrap().1
    };
    let addr = |k: u8| ([192, 168, 1, 100 + k], 40000);
    for k in 0..16u8 {
        assert_eq!(fail(&mut s, &mut w, addr(k), 100 * k as u64), Status::AuthFailed, "tracked {k}");
    }
    for k in 16..20u8 {
        assert_eq!(fail(&mut s, &mut w, addr(k), 9_000 + 100 * (k - 16) as u64), Status::AuthFailed, "shared {k}");
    }
    // 10.05 s: addr(0)'s entry (last failure at 0) is quiet; a new address takes it.
    let fresh = ([192, 168, 1, 250], 40000);
    assert_eq!(fail(&mut s, &mut w, fresh, 10_050), Status::AuthFailed);
    assert_eq!(w.call(&mut s, fresh, &req(1, Command::GetChallenge, &[]), 10_100).unwrap().1, Status::Ok, "one failure of its own: no 34");
    // The shared entry still holds four: an untracked address is not limited either.
    assert_eq!(w.call(&mut s, addr(30), &req(2, Command::GetChallenge, &[]), 10_150).unwrap().1, Status::Ok, "shared: four, no 34");
    for t in [10_200u64, 10_300, 10_400] {
        assert_eq!(fail(&mut s, &mut w, fresh, t), Status::AuthFailed);
    }
    assert_eq!(w.call(&mut s, fresh, &req(3, Command::GetChallenge, &[]), 10_450).unwrap().1, Status::Ok, "four of its own");
    assert_eq!(fail(&mut s, &mut w, fresh, 10_500), Status::AuthFailed);
    assert_eq!(w.call(&mut s, fresh, &req(4, Command::GetChallenge, &[]), 10_550).unwrap().1, Status::RateLimited, "its own fifth within 10 s");
}

fn auth_required_count(w: &mut World, s: &mut Server, id: u32, now: u64) -> u64 {
    let r = w.call(s, HOST, &req(id, Command::GetStats, &[]), now).unwrap();
    mgmt::payload::stats(&r.2).map(|e| e.unwrap()).find(|(n, _)| *n == b"mg_auth_required").unwrap().1
}

#[test]
fn authenticated_requests_before_a_secret_exists_t_a1_99() {
    let mut s = Server::new();
    let mut w = World::new();
    // No secret set: 32 with and without a trailer, not executed; ten in 10 s never give 34
    // (0080). Commands whose empty payload is well formed (a malformed one gets 17 first, 0056).
    // The trailer is made with a challenge the radio gave, which stays unused.
    let ch: [u8; 16] = w.call(&mut s, HOST, &req(1, Command::GetChallenge, &[]), 0).unwrap().2.try_into().unwrap();
    let mut b = [0u8; 1000];
    for i in 0..10u32 {
        let cmd = [Command::SetConfig, Command::FactoryReset, Command::Restart, Command::UpdateAbort][i as usize % 4];
        let trailer = (i % 2 == 0).then_some((&[1u8; 32], &ch));
        let n = mgmt::build_request(&mut b, 100 + i, cmd, &[], trailer).unwrap();
        assert_eq!(w.call(&mut s, HOST, &b[..n], 100 + 900 * i as u64).unwrap().1, Status::AuthRequired, "{cmd:?} trailer {}", trailer.is_some());
        assert!(s.take_effects().is_empty(), "not executed");
    }
    assert_eq!(auth_required_count(&mut w, &mut s, 200, 9_500), 10);
    assert_eq!(s.stats.mgmt_auth_failures, 0, "a 32 is no authentication failure");
    assert_eq!(w.call(&mut s, HOST, &req(201, Command::GetChallenge, &[]), 9_600).unwrap().1, Status::Ok);
    // Reads stay answered.
    assert_eq!(w.call(&mut s, HOST, &req(202, Command::Identify, &[]), 9_700).unwrap().1, Status::Ok);
}

#[test]
fn the_management_timers_at_their_boundaries_item_22() {
    // A1.4 repeat: within 5 s a repeat, at exactly 5 s executed again.
    let mut s = Server::new();
    let mut w = World::new();
    let a = w.call(&mut s, HOST, &req(9, Command::GetChallenge, &[]), 0).unwrap().2;
    assert_eq!(w.call(&mut s, HOST, &req(9, Command::GetChallenge, &[]), 4_999).unwrap().2, a, "4999 ms: a repeat");
    assert_ne!(w.call(&mut s, HOST, &req(9, Command::GetChallenge, &[]), 5_000).unwrap().2, a, "5000 ms: executed again");
    // A1.10 challenge: good for 10 s, expired at exactly 10 s.
    w.secret = Some([7; 32]);
    let mut b = [0u8; 1000];
    for (age, want) in [(9_999u64, Status::Ok), (10_000, Status::AuthFailed)] {
        let mut s = Server::new();
        let ch: [u8; 16] = w.call(&mut s, HOST, &req(20, Command::GetChallenge, &[]), 1_000).unwrap().2.try_into().unwrap();
        let n = mgmt::build_request(&mut b, 21, Command::SetConfig, &[], Some((&[7; 32], &ch))).unwrap();
        assert_eq!(w.call(&mut s, HOST, &b[..n], 1_000 + age).unwrap().1, want, "challenge {age} ms old");
    }
    // A1.10 write session: another host is busy until exactly 60 s after the holder's request.
    let other = ([192, 168, 1, 9], 40000);
    for (gap, want) in [(59_999u64, Status::Busy), (60_000, Status::Ok)] {
        let mut s = Server::new();
        assert_eq!(authed(&mut w, &mut s, HOST, 30, Command::ClearLog, &[], 0).0, Status::Ok); // request at 1
        assert_eq!(authed(&mut w, &mut s, other, 40, Command::ClearLog, &[], gap).0, want, "{gap} ms + 1 after the holder");
    }
    // A1.10: the failure count goes on within 10 s of the last failure and starts again at 10 s.
    let mut s = Server::new();
    for i in 0..4u32 {
        let n = mgmt::build_request(&mut b, 100 + i, Command::SetConfig, &[], Some((&[1; 32], &[2; 16]))).unwrap();
        assert_eq!(w.call(&mut s, HOST, &b[..n], 100 * i as u64).unwrap().1, Status::AuthFailed);
    }
    let n = mgmt::build_request(&mut b, 110, Command::SetConfig, &[], Some((&[1; 32], &[2; 16]))).unwrap();
    assert_eq!(w.call(&mut s, HOST, &b[..n], 300 + 10_000).unwrap().1, Status::AuthFailed, "10 s after the 4th: the count starts again");
    let n = mgmt::build_request(&mut b, 111, Command::SetConfig, &[], Some((&[1; 32], &[2; 16]))).unwrap();
    assert_eq!(w.call(&mut s, HOST, &b[..n], 10_400).unwrap().1, Status::AuthFailed, "2 failures, not 6: no 34");
}

#[test]
fn an_allow_entry_of_a_32_bit_prefix_is_taken_33_is_not_item_22() {
    use g7250_proto::mgmt::payload::Config;
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    for (len, want) in [(32u8, Status::Ok), (33, Status::InvalidConfig)] {
        let mut c = Config { allow_count: Some(1), ..Default::default() };
        c.allow[0] = ([192, 168, 1, 7], len);
        let mut b = [0u8; 256];
        let n = c.encode(&mut b).unwrap();
        assert_eq!(authed(&mut w, &mut s, HOST, 10 + len as u32 * 10, Command::SetConfig, &b[..n], len as u64 * 1000).0, want, "/{len}");
    }
}

#[test]
fn five_failures_in_10_s_give_34_and_a_32_does_not_count() {
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    let mut b = [0u8; 1000];
    // Four wrong HMACs (33), then ten requests without a trailer (32): still no 34.
    for i in 0..4u32 {
        let n = mgmt::build_request(&mut b, 100 + i, Command::SetConfig, &[], Some((&[1; 32], &[2; 16]))).unwrap();
        assert_eq!(w.call(&mut s, HOST, &b[..n], 100 * i as u64).unwrap().1, Status::AuthFailed);
    }
    for i in 0..10u32 {
        assert_eq!(w.call(&mut s, HOST, &req(120 + i, Command::SetConfig, &[]), 400 + 60 * i as u64).unwrap().1, Status::AuthRequired);
    }
    // The fifth 33 within 10 s: from then on 34, also for GET_CHALLENGE.
    let n = mgmt::build_request(&mut b, 140, Command::SetConfig, &[], Some((&[1; 32], &[2; 16]))).unwrap();
    assert_eq!(w.call(&mut s, HOST, &b[..n], 1_100).unwrap().1, Status::AuthFailed);
    let n = mgmt::build_request(&mut b, 200, Command::SetConfig, &[], Some((&[1; 32], &[2; 16]))).unwrap();
    assert_eq!(w.call(&mut s, HOST, &b[..n], 1_200).unwrap().1, Status::RateLimited);
    assert_eq!(w.call(&mut s, HOST, &req(201, Command::GetChallenge, &[]), 1_300).unwrap().1, Status::RateLimited);
    // Reads stay answered; 10 s after the last failure the limit lifts.
    assert_eq!(w.call(&mut s, HOST, &req(202, Command::Identify, &[]), 1_400).unwrap().1, Status::Ok);
    assert_eq!(w.call(&mut s, HOST, &req(203, Command::GetChallenge, &[]), 11_099).unwrap().1, Status::RateLimited);
    assert_eq!(w.call(&mut s, HOST, &req(204, Command::GetChallenge, &[]), 11_100).unwrap().1, Status::Ok);
}

#[test]
fn a_32_with_a_secret_set_leaves_the_challenge_usable_t_a1_99() {
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    let ch: [u8; 16] = w.call(&mut s, HOST, &req(1, Command::GetChallenge, &[]), 0).unwrap().2.try_into().unwrap();
    // No trailer: 32, the challenge still there.
    assert_eq!(w.call(&mut s, HOST, &req(2, Command::SetConfig, &[]), 100).unwrap().1, Status::AuthRequired);
    let mut b = [0u8; 1000];
    let n = mgmt::build_request(&mut b, 4, Command::SetConfig, &[], Some((&[7; 32], &ch))).unwrap();
    assert_eq!(w.call(&mut s, HOST, &b[..n], 200).unwrap().1, Status::Ok);
    // A wrong HMAC: 33, counted as a failure, not as a 32.
    let ch: [u8; 16] = w.call(&mut s, HOST, &req(6, Command::GetChallenge, &[]), 300).unwrap().2.try_into().unwrap();
    let n = mgmt::build_request(&mut b, 8, Command::SetConfig, &[], Some((&[8; 32], &ch))).unwrap();
    assert_eq!(w.call(&mut s, HOST, &b[..n], 400).unwrap().1, Status::AuthFailed);
    assert_eq!(s.stats.mgmt_auth_failures, 1);
    assert_eq!(auth_required_count(&mut w, &mut s, 10, 500), 1);
}

#[test]
fn authenticated_with_secret_and_challenge_reaches_the_command() {
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    let ch = w.call(&mut s, HOST, &req(1, Command::GetChallenge, &[]), 0).unwrap().2;
    let ch: [u8; 16] = ch.try_into().unwrap();
    let mut b = [0u8; 1000];
    let n = mgmt::build_request(&mut b, 2, Command::SetConfig, &[], Some((&[7; 32], &ch))).unwrap();
    // Verified; an empty SET_CONFIG changes nothing and answers every item.
    assert_eq!(w.call(&mut s, HOST, &b[..n], 100).unwrap().1, Status::Ok);
    // The challenge is used up: the same request with a new id fails.
    let n = mgmt::build_request(&mut b, 3, Command::SetConfig, &[], Some((&[7; 32], &ch))).unwrap();
    assert_eq!(w.call(&mut s, HOST, &b[..n], 200).unwrap().1, Status::AuthFailed);
    // A challenge older than 10 s is no good.
    let ch = w.call(&mut s, HOST, &req(4, Command::GetChallenge, &[]), 1000).unwrap().2;
    let ch: [u8; 16] = ch.try_into().unwrap();
    let n = mgmt::build_request(&mut b, 5, Command::SetConfig, &[], Some((&[7; 32], &ch))).unwrap();
    assert_eq!(w.call(&mut s, HOST, &b[..n], 12_000).unwrap().1, Status::AuthFailed);
}

#[test]
fn first_secret_window_t_a1_04_t_a1_16() {
    // T-A1-16 (A1.10): the window closes 300 s after network up; a restart inside it opens it again
    // for 300 s.
    let mut s = Server::new();
    assert_eq!(s.window(0, false), (false, 0)); // network not up yet
    s.network_up(1000);
    assert_eq!(s.window(1000, false), (true, 300));
    assert_eq!(s.window(1000 + FIRST_SECRET_WINDOW_MS - 1, false), (true, 1));
    assert_eq!(s.window(1000 + FIRST_SECRET_WINDOW_MS, false), (false, 0));
    assert_eq!(s.window(2000, true), (false, 0)); // secret set
    let mut w = World::new();
    let p = w.call(&mut s, HOST, &req(1, Command::Identify, &[]), 61_000).unwrap().2;
    assert_eq!(Identify::decode(&p).unwrap().window, (true, 240));
    // A restart at 100 s (inside the window): a new server, network up again at its 2 s.
    let mut s = Server::new();
    s.network_up(2_000);
    assert_eq!(s.window(2_000, false), (true, 300), "open again for 300 s");
    assert_eq!(s.window(2_000 + FIRST_SECRET_WINDOW_MS - 1, false), (true, 1));
    assert_eq!(s.window(2_000 + FIRST_SECRET_WINDOW_MS, false), (false, 0), "closed 300 s after this start's network up");
}

#[test]
fn reply_caps() {
    let mut s = Server::new();
    let mut w = World::new();
    // 20 per second per source.
    let ok = (0..30u32).filter(|i| w.call(&mut s, HOST, &req(1000 + i, Command::GetStats, &[]), 0).is_some()).count();
    assert_eq!(ok, 20);
    // 10 IDENTIFY per second from outside the subnet, whatever the source.
    let mut s = Server::new();
    let ok = (0..30u16).filter(|i| w.call(&mut s, ([10, 0, 1, *i as u8], 5000), &req(*i as u32, Command::Identify, &[]), 0).is_some()).count();
    assert_eq!(ok, 10);
    // Non-requests are dropped and counted.
    let mut r = req(1, Command::Identify, &[]);
    r[6] = 2;
    assert!(w.call(&mut s, HOST, &r, 0).is_none());
    assert_eq!(s.stats.mgmt_dropped_not_request, 1);
}

fn authed(w: &mut World, s: &mut Server, src: ([u8; 4], u16), id: u32, cmd: Command, payload: &[u8], now: u64) -> (Status, Vec<u8>) {
    let ch = w.call(s, src, &req(id, Command::GetChallenge, &[]), now).unwrap().2;
    let ch: [u8; 16] = ch.try_into().unwrap();
    let mut b = [0u8; 1000];
    let n = mgmt::build_request(&mut b, id + 1, cmd, payload, Some((w.secret.as_ref().unwrap(), &ch))).unwrap();
    let r = w.call(s, src, &b[..n], now + 1).unwrap();
    (r.1, r.2)
}

#[test]
fn first_secret_only_in_the_window_t_a1_04() {
    use g7250_radio::mgmt::Effect;
    let mut s = Server::new();
    let mut w = World::new();
    // Network not up: window closed.
    assert_eq!(w.call(&mut s, HOST, &req(1, Command::SetFirstSecret, &[7; 32]), 0).unwrap().1, Status::FirstSecretClosed);
    s.network_up(0);
    s.take_effects();
    assert_eq!(w.call(&mut s, HOST, &req(2, Command::SetFirstSecret, &[7; 31]), 10).unwrap().1, Status::Malformed);
    assert_eq!(w.call(&mut s, HOST, &req(3, Command::SetFirstSecret, &[7; 32]), 20).unwrap().1, Status::Ok);
    assert_eq!(s.take_effects().as_slice(), &[Effect::SetSecret([7; 32])]);
    // Used up: a second claim is refused even before the secret is stored.
    assert_eq!(w.call(&mut s, HOST, &req(4, Command::SetFirstSecret, &[8; 32]), 30).unwrap().1, Status::FirstSecretClosed);
    // The claim is logged with its source.
    let log = w.call(&mut s, HOST, &req(5, Command::ReadLog, &[0, 0, 0, 0]), 40).unwrap().2;
    let e: Vec<_> = mgmt::payload::log_entries(&log).map(|e| String::from_utf8(e.unwrap().text.to_vec()).unwrap()).collect();
    assert!(e.iter().any(|t| t.contains("first secret set by 192.168.1.5:50000")), "{e:?}");
}

#[test]
fn write_session_one_holder_restart_exempt() {
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    let other = ([192, 168, 1, 9], 40000);
    assert_eq!(authed(&mut w, &mut s, HOST, 10, Command::ClearLog, &[], 0).0, Status::Ok);
    // Another host's write within 60 s: busy.
    assert_eq!(authed(&mut w, &mut s, other, 20, Command::ClearLog, &[], 1000).0, Status::Busy);
    // RESTART is exempt.
    assert_eq!(authed(&mut w, &mut s, other, 30, Command::Restart, &[], 2000).0, Status::Ok);
    // One commanded reset at a time: a second RESTART gets 1, a FACTORY_RESET 35.
    assert_eq!(authed(&mut w, &mut s, HOST, 40, Command::Restart, &[], 3000).0, Status::InProgress);
    assert_eq!(authed(&mut w, &mut s, HOST, 50, Command::FactoryReset, &[], 4000).0, Status::Busy);
    // After 60 s idle the other host may write.
    let mut s = Server::new();
    assert_eq!(authed(&mut w, &mut s, HOST, 60, Command::ClearLog, &[], 0).0, Status::Ok);
    assert_eq!(authed(&mut w, &mut s, other, 70, Command::ClearLog, &[], 61_000).0, Status::Ok);
    // END_WRITE_SESSION releases it.
    assert_eq!(authed(&mut w, &mut s, other, 80, Command::EndWriteSession, &[], 62_000).0, Status::Ok);
    assert_eq!(authed(&mut w, &mut s, HOST, 90, Command::ClearLog, &[], 62_100).0, Status::Ok);
}

#[test]
fn change_secret_unmasks_with_the_request_challenge_t_a1_22() {
    // T-A1-22: the server stores the new secret (Effect::SetSecret), unmasked with the request's challenge.
    use g7250_radio::mgmt::Effect;
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    let ch = w.call(&mut s, HOST, &req(1, Command::GetChallenge, &[]), 0).unwrap().2;
    let ch: [u8; 16] = ch.try_into().unwrap();
    let wire = mgmt::auth::change_secret_mask(&[7; 32], &ch, &[9; 32]);
    let mut b = [0u8; 1000];
    let n = mgmt::build_request(&mut b, 2, Command::ChangeSecret, &wire, Some((&[7; 32], &ch))).unwrap();
    s.take_effects();
    assert_eq!(w.call(&mut s, HOST, &b[..n], 1).unwrap().1, Status::Ok);
    assert_eq!(s.take_effects().as_slice(), &[Effect::SetSecret([9; 32])]);
}

#[test]
fn set_config_validated_as_a_whole_t_a1_28() {
    use g7250_proto::mgmt::payload::Config;
    use g7250_radio::mgmt::Effect;
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    let enc = |c: &Config| {
        let mut b = [0u8; 256];
        let n = c.encode(&mut b).unwrap();
        b[..n].to_vec()
    };
    // Static without an address: invalid.
    let c = Config { address_mode: Some(1), ..Default::default() };
    assert_eq!(authed(&mut w, &mut s, HOST, 10, Command::SetConfig, &enc(&c), 0).0, Status::InvalidConfig);
    // Looser than built-in: 49.
    let c = Config { max_tx_time_ms: Some(400_000), ..Default::default() };
    assert_eq!(authed(&mut w, &mut s, HOST, 20, Command::SetConfig, &enc(&c), 10).0, Status::NotAllowed);
    // S2 needs the build's P-PWR-2: 62 without it (with it, 2.5 is stricter than the build's 3.0: stored).
    let c = Config { swr_s2_x100: Some(250), ..Default::default() };
    let want = if g7250_radio::calset::build_s2_t3().is_some() { Status::Ok } else { Status::NeedsCalibration };
    assert_eq!(authed(&mut w, &mut s, HOST, 30, Command::SetConfig, &enc(&c), 20).0, want);
    // Level 2 and region 1 are not in this version.
    let c = Config { default_level: Some(2), ..Default::default() };
    assert_eq!(authed(&mut w, &mut s, HOST, 40, Command::SetConfig, &enc(&c), 30).0, Status::InvalidConfig);
    // A valid static address: stored, applied after the reply, every item answered.
    s.take_effects();
    let c = Config { address_mode: Some(1), address: Some([192, 168, 1, 50]), netmask: Some([255, 255, 255, 0]), gateway: Some([192, 168, 1, 1]), ..Default::default() };
    let (st, p) = authed(&mut w, &mut s, HOST, 50, Command::SetConfig, &enc(&c), 40);
    assert_eq!(st, Status::Ok);
    let back = Config::decode(&p).unwrap();
    assert_eq!(back.address, Some([192, 168, 1, 50]));
    assert_eq!(back.address_mode, Some(1));
    assert_eq!(back.netmask, Some([255, 255, 255, 0]), "every item after the change");
    let fx = s.take_effects();
    assert!(matches!(fx[0], Effect::SetConfig(..)));
    assert_eq!(fx[1], Effect::ApplyNetwork);
    // A band limit against the built-in value of its band (0079): 100 W on HF, 0 W at 50 MHz
    // until P-PWR-2; an index with no band is invalid.
    let band = |i: usize, l: u16| Config { band_limit: core::array::from_fn(|j| (j == i).then_some(l)), ..Default::default() };
    // The 50 MHz maximum is P50 of the build's P-PWR-2 (0079): 0 W without it, so any limit
    // above 0 is 49; the emulator keying build's 90 W accepts up to 90 W.
    let p50 = g7250_radio::record::TX_BANDS[9].2;
    let at_50 = if p50 == 0 { Status::NotAllowed } else { Status::Ok };
    let cases = [(0, 1001, Status::NotAllowed), (8, 1001, Status::NotAllowed), (9, 1, at_50), (9, 500, if p50 >= 500 { Status::Ok } else { Status::NotAllowed }), (9, p50 + 1, Status::NotAllowed), (10, 0, Status::InvalidConfig), (8, 1000, Status::Ok), (9, 0, Status::Ok)];
    for (k, (i, l, want)) in cases.into_iter().enumerate() {
        let id = 60 + 2 * k as u32;
        assert_eq!(authed(&mut w, &mut s, HOST, id, Command::SetConfig, &enc(&band(i, l)), 1000 + 1000 * k as u64).0, want, "band {i} limit {l}");
        s.take_effects();
    }
    // T-A1-28: on every band but 50 MHz a limit up to 100 W is accepted.
    for i in 0..9 {
        assert_eq!(authed(&mut w, &mut s, HOST, 100 + 2 * i as u32, Command::SetConfig, &enc(&band(i, 1000)), 20_000 + 1000 * i as u64).0, Status::Ok, "band {i} at 100 W");
        s.take_effects();
    }
    // T-A1-28: no command changes a built-in value: after these writes the looser values still get 49.
    let c = Config { max_tx_time_ms: Some(400_000), ..Default::default() };
    assert_eq!(authed(&mut w, &mut s, HOST, 200, Command::SetConfig, &enc(&c), 40_000).0, Status::NotAllowed);
    assert_eq!(authed(&mut w, &mut s, HOST, 202, Command::SetConfig, &enc(&band(0, 1001)), 41_000).0, Status::NotAllowed);
    assert_eq!(authed(&mut w, &mut s, HOST, 204, Command::SetConfig, &enc(&band(9, p50 + 1)), 42_000).0, Status::NotAllowed);
}

/// T-A1-28: GET_CONFIG and SET_CONFIG answer every item of Table M-3, so tag 8 holds one TLV
/// per `tx_band` with its persistent value: the built-in maximum where nothing tightens it (A3.4
/// rule 1), the tightened value where something does. The stored record is not changed by this.
#[test]
fn every_band_limit_is_answered_also_where_none_is_stored() {
    use g7250_proto::mgmt::payload::{Config, MAX_BANDS};
    use g7250_radio::record::TX_BANDS;
    let enc = |c: &Config| {
        let mut b = [0u8; 256];
        let n = c.encode(&mut b).unwrap();
        b[..n].to_vec()
    };
    let builtin: Vec<Option<u16>> = (0..MAX_BANDS).map(|i| TX_BANDS.get(i).map(|b| b.2)).collect();
    let mut s = Server::new();
    let mut w = World::new();
    w.config = enc(&Config::factory());
    let tags8 = |p: &[u8]| g7250_proto::mgmt::tlv::iter(p).filter(|t| t.unwrap().0 == 8).count();
    let p = w.call(&mut s, HOST, &req(1, Command::GetConfig, &[]), 0).unwrap().2;
    let c = Config::decode(&p).unwrap();
    assert_eq!(c.band_limit.to_vec(), builtin, "factory configuration: every band, built-in");
    assert_eq!(tags8(&p), TX_BANDS.len(), "one TLV per band");
    assert_eq!((c.max_tx_time_ms, c.address_mode), (Some(300_000), Some(0)), "the other items as stored");
    // A tightened band keeps its value; the rest stay built-in.
    let mut t = Config::factory();
    t.band_limit[4] = Some(500);
    w.config = enc(&t);
    let c = Config::decode(&w.call(&mut s, HOST, &req(2, Command::GetConfig, &[]), 0).unwrap().2).unwrap();
    let mut want = builtin.clone();
    want[4] = Some(500);
    assert_eq!(c.band_limit.to_vec(), want);
    // SET_CONFIG of another item answers the same; what it stores has only the tightened band.
    w.secret = Some([7; 32]);
    s.take_effects();
    let (st, p) = authed(&mut w, &mut s, HOST, 10, Command::SetConfig, &enc(&Config { default_level: Some(1), ..Default::default() }), 0);
    assert_eq!(st, Status::Ok);
    assert_eq!(Config::decode(&p).unwrap().band_limit.to_vec(), want);
    let fx = s.take_effects();
    let Effect::SetConfig(v, _) = &fx[0] else { panic!("{fx:?}") };
    let stored = Config::decode(v).unwrap();
    assert_eq!(stored.band_limit.iter().filter(|l| l.is_some()).count(), 1, "the store holds what was written");
    assert_eq!(stored.band_limit[4], Some(500));
    // A stored record that does not decode is answered as it is.
    w.config = vec![8, 2, 0, 0];
    assert_eq!(w.call(&mut s, HOST, &req(3, Command::GetConfig, &[]), 0).unwrap().2, vec![8, 2, 0, 0]);
}

/// T-A1-28 (A1.6 C-3): a loosening toward the built-in value is accepted and logged in one entry
/// per item with the old value, the new value and the source; a tightening and an unchanged value
/// are not logged as a loosening.
#[test]
fn a_c3_loosening_is_logged_with_old_new_and_source_t_a1_28() {
    use g7250_proto::mgmt::payload::Config;
    let enc = |c: &Config| {
        let mut b = [0u8; 256];
        let n = c.encode(&mut b).unwrap();
        b[..n].to_vec()
    };
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    let mut t = Config::factory();
    t.max_tx_time_ms = Some(200_000);
    t.band_limit[0] = Some(300);
    t.band_limit[2] = Some(400);
    w.config = enc(&t);
    let mut c = Config { max_tx_time_ms: Some(250_000), ..Default::default() };
    c.band_limit[0] = Some(500);
    c.band_limit[1] = Some(200); // nothing stored: from the built-in value, a tightening
    c.band_limit[2] = Some(400); // unchanged
    let (st, _) = authed(&mut w, &mut s, HOST, 10, Command::SetConfig, &enc(&c), 1000);
    assert_eq!(st, Status::Ok);
    let log = w.call(&mut s, HOST, &req(20, Command::ReadLog, &[0, 0, 0, 0]), 2000).unwrap().2;
    let e: Vec<_> = mgmt::payload::log_entries(&log).map(|e| String::from_utf8(e.unwrap().text.to_vec()).unwrap()).collect();
    let loose: Vec<_> = e.iter().filter(|t| t.starts_with("C-3 loosened")).cloned().collect();
    assert_eq!(
        loose,
        ["C-3 loosened: max_tx_time_ms 200000 -> 250000 by 192.168.1.5:50000", "C-3 loosened: band_limit[0] 300 -> 500 by 192.168.1.5:50000"],
        "{e:?}"
    );
    // The longest entry there can be (Table M-3: 16 bands, 0.1 W; the longest source) fits a
    // log line whole.
    let n = "C-3 loosened: band_limit[15] 1000 -> 1000 by 169.254.255.255:65535".len();
    assert!(n <= g7250_safety::logring::TEXT, "{n}");
}

#[test]
// This build holds no board value: not the emulator keying build, whose simulated ones a full set
// calibrates (0129 (a); calset's the_emulator_keying_builds_simulated_board_values_decode_..._0129).
#[cfg(not(feature = "emu-keys"))]
fn a_set_with_every_unit_value_of_the_freeze_rule_is_stored_but_this_build_answers_tx_calibrated_0_m4_step_1() {
    // A1.12 item 3, 0094 (b): the reply's byte 32 is record tx bit 4 as the set gives it. A set
    // with a valid value of each of the 8 unit values of the freeze rule is taken, but this build
    // holds no part of the rule (g7250_safety::freeze::BUILD_HOLDS), so 0.
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    let mut rx2 = vec![0u8, 5, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0x40];
    rx2.extend_from_slice(&[0; 10]);
    let mut sen1 = vec![0u8, 1, 0b1011];
    sen1.extend_from_slice(&4095u16.to_be_bytes());
    sen1.extend_from_slice(&20_000_000u32.to_be_bytes());
    sen1.push(1);
    for c in [10_000_000u32, 1_000_000, 10_000_000, 1_000_000, 0, 0] {
        sen1.extend_from_slice(&c.to_be_bytes());
    }
    // Table P-4: a count of 1, then PA current, linear.
    let mut sen6 = vec![1u8, 5, 0, 0];
    sen6.extend_from_slice(&(-100i32).to_be_bytes());
    sen6.extend_from_slice(&7_326_008i32.to_be_bytes());
    let entries: [(&str, Vec<u8>); 7] = [
        ("P-RF-2", vec![0, 0, 0, 10, 0]),
        ("P-PWR-1", vec![1, 2, 0, 0, 0, 0, 0, 255, 0, 1, 134, 160]),
        ("P-PWR-5", vec![0, 1, 0, 2, 0, 3]),
        ("P-SEN-1", sen1),
        ("P-SEN-3", vec![0, 0, 0, 100, 0, 0, 0, 10, 0, 0, 0, 10]),
        ("P-SEN-6", sen6),
        ("P-RX-2", rx2),
    ];
    let mut set = vec![0, 0, 0, 1, 3, b'c', b'a', b'l'];
    for (id, v) in &entries {
        set.push(id.len() as u8);
        set.extend_from_slice(id.as_bytes());
        set.extend_from_slice(&(v.len() as u16).to_be_bytes());
        set.extend_from_slice(v);
    }
    let (st, p) = authed(&mut w, &mut s, HOST, 10, Command::SetCalibration, &set, 0);
    assert_eq!((st, p.len(), p[32]), (Status::Ok, 33, 0), "taken; TX calibrated 0 in this build");
    assert!(matches!(s.take_effects().as_slice(), [g7250_radio::mgmt::Effect::SetCalibration(_)]));
    // The set holds every unit value of the rule (P-ATU-1 is a board value since 0122), so with
    // the build's part, P-ATU-1 included, bit 4 is 1; the same set with a P-ATU-1 entry, whatever
    // its bytes, gets 48 as a board id and nothing is stored (0122 (b); A1.12 item 1).
    let build = g7250_safety::freeze::FREEZE_RULE.iter().filter(|e| e.1 == g7250_safety::freeze::Held::Build).map(|e| e.0).collect::<Vec<_>>();
    assert!(g7250_radio::calset::values::tx_bit_4_with(&set[8..], &build), "the set's part and the build's part: 1");
    let mut with_atu = set.clone();
    with_atu.push(7);
    with_atu.extend_from_slice(b"P-ATU-1");
    with_atu.extend_from_slice(&1u16.to_be_bytes());
    with_atu.push(1);
    let (st, _) = authed(&mut w, &mut s, HOST, 20, Command::SetCalibration, &with_atu, 10);
    assert_eq!(st, Status::InvalidConfig, "P-ATU-1, a board id: 48");
    assert!(s.take_effects().is_empty(), "nothing stored");
}

#[test]
fn calibration_refused_during_a_p2_session_t_a1_63() {
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    w.p2 = true;
    let set = [0, 0, 0, 1, 0];
    assert_eq!(authed(&mut w, &mut s, HOST, 10, Command::SetCalibration, &set, 0).0, Status::P2SessionRuns);
    w.p2 = false;
    let (st, p) = authed(&mut w, &mut s, HOST, 20, Command::SetCalibration, &set, 10);
    assert_eq!((st, p.len(), p[32]), (Status::Ok, 33, 0));
    // Return to stock and vendor recovery: always 56, after the checks for 50 and 58 (Table A1-2
    // rows 0x0050, 0x0051; T-A1-52).
    assert_eq!(authed(&mut w, &mut s, HOST, 30, Command::ReturnToStock, &[], 20).0, Status::NotSupported);
    assert_eq!(authed(&mut w, &mut s, HOST, 31, Command::EnterVendorRecovery, &[], 21).0, Status::NotSupported);
    w.armed = true;
    assert_eq!(authed(&mut w, &mut s, HOST, 32, Command::ReturnToStock, &[], 22).0, Status::Armed);
    assert_eq!(authed(&mut w, &mut s, HOST, 33, Command::EnterVendorRecovery, &[], 23).0, Status::Armed);
    // During another firmware update: 58, before 50.
    w.up.began = true;
    assert_eq!(authed(&mut w, &mut s, HOST, 34, Command::ReturnToStock, &[], 24).0, Status::UpdateInProgress);
    assert_eq!(authed(&mut w, &mut s, HOST, 35, Command::EnterVendorRecovery, &[], 25).0, Status::UpdateInProgress);
    w.armed = false;
    assert_eq!(authed(&mut w, &mut s, HOST, 36, Command::ReturnToStock, &[], 26).0, Status::UpdateInProgress);
    w.up.began = false;
    w.armed = true;
    // T-A1-52 (A1.8a item 6): a foreign UPDATE_BEGIN while armed gets 50 too, and none of the
    // three drops the arm or touches the TX state (no effect at all).
    let mut foreign = package(1300, 2);
    foreign[0] = 1;
    let _ = s.take_effects();
    // (A second later: under the 20 replies per second per source, A1.10.)
    assert_eq!(authed(&mut w, &mut s, HOST, 40, Command::UpdateBegin, &foreign, 1_030).0, Status::Armed);
    assert_eq!(authed(&mut w, &mut s, HOST, 42, Command::ReturnToStock, &[], 1_031).0, Status::Armed);
    assert_eq!(authed(&mut w, &mut s, HOST, 44, Command::EnterVendorRecovery, &[], 1_032).0, Status::Armed);
    assert!(s.take_effects().is_empty(), "a 50 changes nothing");
}

#[test]
fn p_rx_2_that_does_not_decode_gets_48() {
    // A1.12 item 1: a value that does not decode gets 48 and changes nothing; P-RX-2 per Table
    // P-1 (0060).
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    let entry = |v: &[u8]| {
        let mut e = vec![0, 0, 0, 1, 0, 6];
        e.extend_from_slice(b"P-RX-2");
        e.extend_from_slice(&(v.len() as u16).to_be_bytes());
        e.extend_from_slice(v);
        e
    };
    let bad = entry(&[0, 3]); // offset 3, no rate
    assert_eq!(authed(&mut w, &mut s, HOST, 10, Command::SetCalibration, &bad, 0).0, Status::InvalidConfig);
    assert!(s.take_effects().is_empty(), "nothing stored");
    let mut good = vec![0x01, 1, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0x40];
    good.extend_from_slice(&[0; 10]);
    let (st, _) = authed(&mut w, &mut s, HOST, 20, Command::SetCalibration, &entry(&good), 10);
    assert_eq!(st, Status::Ok);
    assert!(matches!(s.take_effects()[0], Effect::SetCalibration(_)));
}

#[test]
fn a_table_p4_value_that_does_not_decode_gets_48_and_a_good_one_is_stored_0106() {
    // Under 0094 (b) a set holds unit values only, so the Table P-1 (formerly P-4) values a set can carry are the
    // unit ones (P-RF-2, P-SEN-3, P-SEN-5, P-PWR-1, P-PWR-5); a board one (P-TIM-2) is 48 whatever
    // its contents, and its encoding serves the build (0106 item 4).
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    let entry = |id: &str, v: &[u8]| {
        let mut e = vec![0, 0, 0, 1, 0, id.len() as u8];
        e.extend_from_slice(id.as_bytes());
        e.extend_from_slice(&(v.len() as u16).to_be_bytes());
        e.extend_from_slice(v);
        e
    };
    // P-RF-2 (unit) of 4 bytes: 48, nothing stored; of 5: stored.
    assert_eq!(authed(&mut w, &mut s, HOST, 10, Command::SetCalibration, &entry("P-RF-2", &[0, 0, 5, 220]), 0).0, Status::InvalidConfig);
    assert!(s.take_effects().is_empty());
    assert_eq!(authed(&mut w, &mut s, HOST, 20, Command::SetCalibration, &entry("P-RF-2", &[0, 0, 5, 220, 1]), 10).0, Status::Ok);
    assert!(matches!(s.take_effects()[0], Effect::SetCalibration(_)));
    // P-TIM-2 (board): a good value is 48 too.
    assert_eq!(authed(&mut w, &mut s, HOST, 30, Command::SetCalibration, &entry("P-TIM-2", &[0, 0, 16, 0, 0, 7, 161, 32]), 20).0, Status::InvalidConfig);
}

#[test]
fn a_p_pwr_1_whose_power_falls_as_drive_rises_gets_48_and_a_flat_top_is_stored_0136_t_a1_105() {
    // 0136 (a), T-A1-105's case: within a set, forward power falling from one point to the next
    // does not decode: 48, nothing stored; equal powers (a flat top at saturation) are stored.
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    let entry = |v: &[u8]| {
        let mut e = vec![0, 0, 0, 1, 0, 7];
        e.extend_from_slice(b"P-PWR-1");
        e.extend_from_slice(&(v.len() as u16).to_be_bytes());
        e.extend_from_slice(v);
        e
    };
    let pts = |p: &[(u8, u32)]| {
        let mut v = vec![1u8, p.len() as u8];
        for (d, mw) in p {
            v.push(*d);
            v.extend_from_slice(&mw.to_be_bytes());
        }
        v
    };
    let falling = pts(&[(0, 0), (200, 90_000), (255, 80_000)]);
    assert_eq!(authed(&mut w, &mut s, HOST, 10, Command::SetCalibration, &entry(&falling), 0).0, Status::InvalidConfig);
    assert!(s.take_effects().is_empty(), "nothing stored");
    let flat = pts(&[(0, 0), (200, 90_000), (255, 90_000)]);
    assert_eq!(authed(&mut w, &mut s, HOST, 20, Command::SetCalibration, &entry(&flat), 10).0, Status::Ok);
    assert!(matches!(s.take_effects()[0], Effect::SetCalibration(_)));
}

#[test]
fn a_board_value_in_a_set_gets_48_and_a_unit_value_is_stored_0094_b() {
    // 0094 (b) item 3: board values are built in, never written over the network.
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    let entry = |id: &str, v: &[u8]| {
        let mut e = vec![0, 0, 0, 1, 0, id.len() as u8];
        e.extend_from_slice(id.as_bytes());
        e.extend_from_slice(&(v.len() as u16).to_be_bytes());
        e.extend_from_slice(v);
        e
    };
    assert_eq!(authed(&mut w, &mut s, HOST, 10, Command::SetCalibration, &entry("P-PWR-2", &[0; 60]), 0).0, Status::InvalidConfig);
    assert!(s.take_effects().is_empty(), "nothing stored");
    // P-PWR-1's own encoding (0106): n 1, k 2 points.
    let p_pwr_1 = [1u8, 2, 0, 0, 0, 0, 0, 255, 0, 1, 134, 160];
    assert_eq!(authed(&mut w, &mut s, HOST, 20, Command::SetCalibration, &entry("P-PWR-1", &p_pwr_1), 10).0, Status::Ok, "a unit value");
}

#[test]
fn p_rx_2_candidate_only_in_a_test_build() {
    // The T-B6-28 route (Annex P; 0060): a set with source "p-rx-2-candidate" holding P-RX-2
    // alone. A product build refuses it with 48; a test build takes it (the board keeps it in RAM).
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    let cand = |entries: &[(&[u8], &[u8])]| {
        let src = g7250_radio::calset::CANDIDATE_SOURCE;
        let mut e = vec![0, 0, 0, 1, src.len() as u8];
        e.extend_from_slice(src);
        for (id, v) in entries {
            e.push(id.len() as u8);
            e.extend_from_slice(id);
            e.extend_from_slice(&(v.len() as u16).to_be_bytes());
            e.extend_from_slice(v);
        }
        e
    };
    let mut good = vec![0x00, 5, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0x40];
    good.extend_from_slice(&[0; 10]);
    let one = cand(&[(b"P-RX-2", &good)]);
    assert_eq!(authed(&mut w, &mut s, HOST, 10, Command::SetCalibration, &one, 0).0, Status::InvalidConfig);
    assert!(s.take_effects().is_empty(), "a product build stores nothing");
    w.prx2_candidates = true;
    let (st, p) = authed(&mut w, &mut s, HOST, 20, Command::SetCalibration, &one, 10);
    assert_eq!((st, p.len(), p[32]), (Status::Ok, 33, 0));
    let e = s.take_effects();
    assert!(matches!(&e[0], Effect::SetCalibration(v) if g7250_radio::calset::candidate(v).is_some()));
    // Not alone, or no P-RX-2: 48 also in a test build.
    let two = cand(&[(b"P-RX-2", &good), (b"P-RF-2", &[1, 2])]);
    assert_eq!(authed(&mut w, &mut s, HOST, 30, Command::SetCalibration, &two, 20).0, Status::InvalidConfig);
    let none = cand(&[(b"P-RF-2", &[1, 2])]);
    assert_eq!(authed(&mut w, &mut s, HOST, 40, Command::SetCalibration, &none, 30).0, Status::InvalidConfig);
    assert!(s.take_effects().is_empty());
    // The session and arm rules of A1.12 still come first.
    w.p2 = true;
    assert_eq!(authed(&mut w, &mut s, HOST, 50, Command::SetCalibration, &one, 40).0, Status::P2SessionRuns);
}

fn package(len: u32, slot: u8) -> Vec<u8> {
    let pkg = Package {
        header_version: 1,
        component: 1,
        hardware_id: 0x00C8,
        min_hw_revision: 0,
        version: mgmt::payload::Version { major: 0, minor: 1, build: 2 },
        length: len,
        sha256: [0x5A; 32],
        signature_len: 0,
        target_slot: slot,
    };
    mgmt::payload::update_begin(0, &pkg).to_vec()
}

#[test]
fn update_begin_with_an_unreadable_header_is_17() {
    // T-A1-81 (0063): a wrong magic or header version 2 cannot be read: 17 in the framing group,
    // nothing begun. (Component 2: 56, in the stager's order; update crate tests.)
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    let mut magic = package(1300, 2);
    magic[1] ^= 0xFF;
    assert_eq!(authed(&mut w, &mut s, HOST, 10, Command::UpdateBegin, &magic, 0).0, Status::Malformed);
    let mut ver = package(1300, 2);
    ver[1 + 4] = 2;
    assert_eq!(authed(&mut w, &mut s, HOST, 20, Command::UpdateBegin, &ver, 10).0, Status::Malformed);
    assert!(!w.up.began);
    assert!(s.take_effects().is_empty());
}

fn block(n: u32, data: &[u8]) -> Vec<u8> {
    let mut b = [0u8; 600];
    let k = mgmt::payload::Block::encode(n, data, &mut b).unwrap();
    b[..k].to_vec()
}

#[test]
fn update_commands_through_the_updater_t_a1_84() {
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    // UPDATE_STATUS is a read: idle.
    let (_, st, p) = w.call(&mut s, HOST, &req(1, Command::UpdateStatus, &[]), 0).unwrap();
    assert_eq!((st, p[0]), (Status::Ok, 0));
    // Armed: every update command 50 (T-A1-33), ROLLBACK too (T-A1-27).
    w.armed = true;
    assert_eq!(authed(&mut w, &mut s, HOST, 100, Command::UpdateBegin, &package(1300, 2), 10000).0, Status::Armed);
    assert_eq!(authed(&mut w, &mut s, HOST, 110, Command::Rollback, &[], 11000).0, Status::Armed);
    assert_eq!(w.call(&mut s, HOST, &req(125, Command::UpdateStatus, &[]), 12_500).unwrap().1, Status::Ok);
    w.armed = false;
    // An image for the running slot: 63, nothing begun (T-A1-67).
    assert_eq!(authed(&mut w, &mut s, HOST, 200, Command::UpdateBegin, &package(1300, 1), 20000).0, Status::RunningSlot);
    assert!(!w.up.began);
    let (st, p) = authed(&mut w, &mut s, HOST, 210, Command::UpdateBegin, &package(1300, 2), 21000);
    assert_eq!((st, &p[..]), (Status::Ok, &[2, 0, 0, 0, 0, 3, 0][..]));
    assert_eq!(s.take_effects().as_slice(), &[Effect::UpdateStarted]);
    // Blocks; a bad CRC is 53.
    let mut bad = block(0, &[1; 512]);
    bad[4] ^= 1;
    assert_eq!(authed(&mut w, &mut s, HOST, 300, Command::UpdateBlock, &bad, 30000).0, Status::BadBlockCrc);
    for n in 0..3u32 {
        let len = if n == 2 { 276 } else { 512 };
        let (st, p) = authed(&mut w, &mut s, HOST, 310 + 10 * n, Command::UpdateBlock, &block(n, &vec![n as u8; len]), 31_000 + 1000 * n as u64);
        assert_eq!((st, &p[4..8]), (Status::Ok, &(n + 1).to_be_bytes()[..]));
    }
    // SWITCH_LEVEL during an update: 58 (T-A1-31).
    assert_eq!(authed(&mut w, &mut s, HOST, 400, Command::SwitchLevel, &[1], 40000).0, Status::UpdateInProgress);
    // A foreign UPDATE_BEGIN during it: 58, not the 56 it gets otherwise (A1.8a item 6; T-A1-52).
    let mut foreign = package(1300, 2);
    foreign[0] = mgmt::payload::BEGIN_FOREIGN; // the flags byte of update_begin
    assert_eq!(foreign, mgmt::payload::update_begin(mgmt::payload::BEGIN_FOREIGN, &mgmt::payload::parse_update_begin(&foreign).unwrap().1).to_vec());
    assert_eq!(authed(&mut w, &mut s, HOST, 405, Command::UpdateBegin, &foreign, 40500).0, Status::UpdateInProgress);
    let (st, p) = authed(&mut w, &mut s, HOST, 410, Command::UpdateVerify, &[], 41000);
    assert_eq!((st, p), (Status::Ok, vec![0x5A; 32]));
    let (st, p) = authed(&mut w, &mut s, HOST, 420, Command::UpdateActivate, &[0], 42000);
    assert_eq!((st, p), (Status::Ok, vec![0]));
    assert_eq!(s.take_effects().as_slice(), &[Effect::Restart(Reason::Activated { slot: 2, version: 0x0001_0002 })]);
    assert!(w.up.activated);
    // One commanded reset at a time.
    assert_eq!(authed(&mut w, &mut s, HOST, 430, Command::Rollback, &[], 43000).0, Status::Busy);
}

#[test]
fn a_store_write_that_fails_turns_the_reply_into_55_also_for_a_repeat() {
    // B2.3 "flash work that fails" (0065 point 2; T-A1-85): the board's store write fails after
    // the command was accepted; the reply, and a repeat of the request, are 55 with no payload.
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    let set = [0, 0, 0, 1, 0];
    let mut out = [0u8; mgmt::MAX_REPLY];
    let (st, _) = authed(&mut w, &mut s, HOST, 10, Command::SetCalibration, &set, 0);
    assert_eq!(st, Status::Ok);
    let n = s.fail_reply(HOST, Status::VerificationFailed, &mut out).unwrap();
    let r = mgmt::parse_reply(&out[..n]).unwrap();
    assert_eq!((r.status, r.payload.len(), r.header.request_id), (Some(Status::VerificationFailed), 0, 11));
}

#[test]
fn update_verify_is_logged_good_and_failed() {
    // A1.7 "every update step": a failed verify names its check, a good one the slot and version.
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    assert_eq!(authed(&mut w, &mut s, HOST, 10, Command::UpdateBegin, &package(1300, 2), 0).0, Status::Ok);
    assert_eq!(authed(&mut w, &mut s, HOST, 20, Command::UpdateVerify, &[], 1000).0, Status::VerificationFailed);
    for n in 0..3u32 {
        let len = if n == 2 { 276 } else { 512 };
        authed(&mut w, &mut s, HOST, 30 + 10 * n, Command::UpdateBlock, &block(n, &vec![n as u8; len]), 2000 + n as u64);
    }
    assert_eq!(authed(&mut w, &mut s, HOST, 70, Command::UpdateVerify, &[], 3000).0, Status::Ok);
    let log = w.call(&mut s, HOST, &req(80, Command::ReadLog, &[0, 0, 0, 0]), 4000).unwrap().2;
    let e: Vec<_> = mgmt::payload::log_entries(&log).map(|e| String::from_utf8(e.unwrap().text.to_vec()).unwrap()).collect();
    assert!(e.iter().any(|t| t == "update verify failed: missing-blocks"), "{e:?}");
    assert!(e.iter().any(|t| t == "update verified: slot B 0.1.2"), "{e:?}");
}

#[test]
fn read_log_flag_bit_1_on_every_page_but_the_last_t_a1_97() {
    // A1.7 (0074 point 6): bit 1 when entries after the page exist at the time of the reply;
    // clear on the last page and on an empty one; a new entry is read from last + 1.
    let mut s = Server::new();
    let mut w = World::new();
    for i in 0..60 {
        s.log.push(i, format_args!("entry {i:02} with some text to fill the page up"));
    }
    let mut first = 0u32;
    let mut pages = vec![];
    loop {
        let p = w.call(&mut s, HOST, &req(100 + pages.len() as u32, Command::ReadLog, &first.to_be_bytes()), 1_000).unwrap().2;
        let seqs: Vec<u32> = mgmt::payload::log_entries(&p).map(|e| e.unwrap().seq).collect();
        let more = w.flags & mgmt::FLAG_MORE != 0;
        if seqs.is_empty() {
            assert!(!more, "an empty page has bit 1 clear");
            break;
        }
        pages.push(more);
        first = seqs.last().unwrap() + 1;
    }
    assert!(pages.len() >= 2, "{pages:?}");
    assert!(pages[..pages.len() - 1].iter().all(|&m| m) && !pages[pages.len() - 1], "{pages:?}");
    s.log.push(2_000, format_args!("a new entry"));
    let p = w.call(&mut s, HOST, &req(200, Command::ReadLog, &first.to_be_bytes()), 2_000).unwrap().2;
    assert_eq!(mgmt::payload::log_entries(&p).count(), 1);
    assert_eq!(w.flags & mgmt::FLAG_MORE, 0);
    // Every other reply has it clear: reads, a challenge, an error reply, an authenticated write.
    for (i, c) in [Command::Identify, Command::GetStats, Command::GetConfig, Command::UpdateStatus, Command::GetChallenge, Command::ClearLog].into_iter().enumerate() {
        w.flags = 0xFF;
        w.call(&mut s, HOST, &req(201 + i as u32, c, &[]), 2_100 + 100 * i as u64).unwrap();
        assert_eq!(w.flags & mgmt::FLAG_MORE, 0, "{c:?}");
    }
    w.secret = Some([7; 32]);
    w.flags = 0xFF;
    assert_eq!(authed(&mut w, &mut s, HOST, 300, Command::ClearLog, &[], 3_000).0, Status::Ok);
    assert_eq!(w.flags & mgmt::FLAG_MORE, 0, "an authenticated write");
}

#[test]
fn an_address_change_ends_the_write_session_and_drops_the_challenges_t_a1_98() {
    // A1.10 (0074 point 9): after a change of address or netmask (the SET_CONFIG answered
    // first), a write with a challenge from before it gets 33, the former holder's session is
    // gone (END_WRITE_SESSION 0, another host not refused with 35); a renewal with the same
    // address changes nothing.
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    let other = ([192, 168, 1, 9], 40000);
    assert_eq!(authed(&mut w, &mut s, HOST, 10, Command::ClearLog, &[], 0).0, Status::Ok);
    // The same address at every request (as after a renewal): the session holds.
    assert_eq!(authed(&mut w, &mut s, other, 20, Command::ClearLog, &[], 500).0, Status::Busy);
    let old = w.call(&mut s, other, &req(30, Command::GetChallenge, &[]), 1_000).unwrap().2;
    let old: [u8; 16] = old.try_into().unwrap();
    // The address changes.
    w.own = [192, 168, 1, 30];
    let mut b = [0u8; 1000];
    let n = mgmt::build_request(&mut b, 40, Command::ClearLog, &[], Some((w.secret.as_ref().unwrap(), &old))).unwrap();
    assert_eq!(w.call(&mut s, other, &b[..n], 3_000).unwrap().1, Status::AuthFailed, "a challenge from before the change (35 if it still counted)");
    assert_eq!(authed(&mut w, &mut s, other, 50, Command::ClearLog, &[], 4_000).0, Status::Ok, "not refused with 35");
    assert_eq!(authed(&mut w, &mut s, HOST, 60, Command::ClearLog, &[], 5_000).0, Status::Busy, "the new holder's session");
    // The former holder's END_WRITE_SESSION after a change: 0, no session of its own left.
    let mut s = Server::new();
    w.own = OWN;
    assert_eq!(authed(&mut w, &mut s, HOST, 70, Command::ClearLog, &[], 0).0, Status::Ok);
    w.own = [192, 168, 1, 30];
    assert_eq!(authed(&mut w, &mut s, HOST, 80, Command::EndWriteSession, &[], 1_000).0, Status::Ok);
    // The former holder: its challenge from before the change gets 33, a new one is accepted and
    // opens a new session (another host then gets 35).
    let mut s = Server::new();
    w.own = OWN;
    assert_eq!(authed(&mut w, &mut s, HOST, 90, Command::ClearLog, &[], 0).0, Status::Ok);
    let old: [u8; 16] = w.call(&mut s, HOST, &req(92, Command::GetChallenge, &[]), 500).unwrap().2.try_into().unwrap();
    w.own = [192, 168, 1, 30];
    assert_eq!(w.call(&mut s, HOST, &signed(93, Command::ClearLog, &[], &[7; 32], &old), 1_000).unwrap().1, Status::AuthFailed, "the old challenge");
    assert_eq!(authed(&mut w, &mut s, HOST, 100, Command::ClearLog, &[], 2_000).0, Status::Ok, "a new challenge");
    assert_eq!(authed(&mut w, &mut s, other, 110, Command::ClearLog, &[], 2_500).0, Status::Busy, "the new session is the former holder's");
    // A renewal with the same address: the challenge and the stored reply stay.
    let ch: [u8; 16] = w.call(&mut s, HOST, &req(120, Command::GetChallenge, &[]), 3_000).unwrap().2.try_into().unwrap();
    let _ = w.call(&mut s, HOST, &req(121, Command::Identify, &[]), 3_100).unwrap();
    let d = signed(122, Command::ClearLog, &[], &[7; 32], &ch);
    assert_eq!(w.call(&mut s, HOST, &d, 3_200).unwrap().1, Status::Ok, "the challenge kept");
    s.reply_sent(HOST, 3_200);
    let _ = w.call(&mut s, other, &req(123, Command::Identify, &[]), 3_300).unwrap();
    let repeats = s.stats.mgmt_repeats;
    assert_eq!(w.call(&mut s, HOST, &d, 3_400).unwrap().1, Status::Ok);
    assert_eq!(s.stats.mgmt_repeats, repeats + 1, "the stored reply kept");
}

#[test]
fn the_idle_time_runs_again_from_the_reply_of_the_holders_request_t_a1_15() {
    // A1.10 (0077 point 2): from the receipt of the holder's request until its reply the idle
    // time does not run; it runs again from the reply. A SET_CALIBRATION received at 55 s whose
    // flash work takes 9 s: replied at 64 s, so the session holds until 124 s, not 115 s.
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    let other = ([192, 168, 1, 9], 40000);
    assert_eq!(authed(&mut w, &mut s, HOST, 10, Command::ClearLog, &[], 0).0, Status::Ok);
    s.reply_sent(HOST, 0);
    assert_eq!(authed(&mut w, &mut s, HOST, 20, Command::SetCalibration, &[0, 0, 0, 1, 0], 55_000).0, Status::Ok);
    s.reply_sent(HOST, 64_000);
    assert_eq!(authed(&mut w, &mut s, other, 30, Command::ClearLog, &[], 64_100).0, Status::Busy, "straight after the reply");
    assert_eq!(authed(&mut w, &mut s, other, 40, Command::ClearLog, &[], 123_900).0, Status::Busy, "under 60 s after the reply");
    assert_eq!(authed(&mut w, &mut s, other, 50, Command::ClearLog, &[], 124_100).0, Status::Ok, "60 s after the reply");
    // A read from the holder, and its reply, refresh nothing: the session lapses 60 s after the
    // last reply of a request that refreshed it.
    let mut s = Server::new();
    assert_eq!(authed(&mut w, &mut s, HOST, 60, Command::ClearLog, &[], 0).0, Status::Ok);
    s.reply_sent(HOST, 1_000);
    assert!(w.call(&mut s, HOST, &req(70, Command::GetStats, &[]), 50_000).is_some());
    s.reply_sent(HOST, 50_000);
    assert_eq!(authed(&mut w, &mut s, other, 80, Command::ClearLog, &[], 60_900).0, Status::Busy);
    assert_eq!(authed(&mut w, &mut s, other, 90, Command::ClearLog, &[], 61_100).0, Status::Ok);
}

#[test]
fn a_retransmission_read_after_slow_flash_work_is_a_repeat() {
    // 0069 point 3 (A1.4): a request whose flash work takes 9 s; its retransmission, read only
    // after the reply (it waited in the socket buffer), is answered from the stored reply and
    // not executed again, because the repeat window counts from the reply.
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    let ch = w.call(&mut s, HOST, &req(1, Command::GetChallenge, &[]), 0).unwrap().2;
    let ch: [u8; 16] = ch.try_into().unwrap();
    let mut b = [0u8; 1000];
    let n = mgmt::build_request(&mut b, 2, Command::SetCalibration, &[0, 0, 0, 1, 0], Some((w.secret.as_ref().unwrap(), &ch))).unwrap();
    let first = w.call(&mut s, HOST, &b[..n], 10).unwrap();
    assert_eq!(first.1, Status::Ok);
    assert_eq!(s.take_effects().len(), 1, "executed once");
    // The store write took 9 s; the reply goes out then.
    s.reply_sent(HOST, 9_010);
    // The retransmission sent during the work, read at 12 s: a repeat.
    let again = w.call(&mut s, HOST, &b[..n], 12_000).unwrap();
    assert_eq!((again.0, again.1, &again.2), (first.0, first.1, &first.2), "the stored reply");
    assert!(s.take_effects().is_empty(), "not executed again");
    // Without the reply stamp it would have been more than 5 s after the receipt: a new request.
}

#[test]
fn rollback_is_logged_with_slots_and_versions() {
    // T-A1-84 (0064 point 3.3): reply 0, the log line, then a commanded reset; 58 during a
    // trial boot.
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    w.up.trial = true;
    assert_eq!(authed(&mut w, &mut s, HOST, 10, Command::Rollback, &[], 0).0, Status::UpdateInProgress);
    assert!(s.take_effects().is_empty());
    w.up.trial = false;
    assert_eq!(authed(&mut w, &mut s, HOST, 20, Command::Rollback, &[], 1000).0, Status::Ok);
    let fx = s.take_effects();
    assert!(matches!(fx.as_slice(), [Effect::Restart(Reason::Rollback(_))]));
    let Effect::Restart(reason) = fx[0].clone() else { unreachable!() };
    s.log.push(1_500, format_args!("something in between"));
    reason.log(&mut s.log.0, 1_600);
    let log = w.call(&mut s, HOST, &req(30, Command::ReadLog, &[0, 0, 0, 0]), 2000).unwrap().2;
    let e: Vec<_> = mgmt::payload::log_entries(&log).map(|e| String::from_utf8(e.unwrap().text.to_vec()).unwrap()).collect();
    assert_eq!(e.last().unwrap(), "rollback commanded: slot A 0.1.2 to slot B 0.1.1");
    assert_eq!(e.iter().filter(|t| t.contains("rollback commanded")).count(), 1, "once, as the last entry");
}

#[test]
fn update_write_failure_is_55_and_logged_and_begin_in_trial_is_58() {
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    w.up.trial = true;
    assert_eq!(authed(&mut w, &mut s, HOST, 100, Command::UpdateBegin, &package(1300, 2), 10000).0, Status::UpdateInProgress);
    w.up.trial = false;
    assert_eq!(authed(&mut w, &mut s, HOST, 110, Command::UpdateBegin, &package(1300, 2), 11000).0, Status::Ok);
    w.up.fail_writes = true;
    assert_eq!(authed(&mut w, &mut s, HOST, 120, Command::UpdateBlock, &block(0, &[0; 512]), 12000).0, Status::VerificationFailed);
    let (st, p) = authed(&mut w, &mut s, HOST, 130, Command::ReadLog, &[0, 0, 0, 0], 13000);
    assert_eq!(st, Status::Ok);
    let text = String::from_utf8_lossy(&p);
    assert!(text.contains("write of block 0 to slot B failed"), "{text}");
    // Abort says a restart is needed.
    let (st, p) = authed(&mut w, &mut s, HOST, 140, Command::UpdateAbort, &[], 14000);
    assert_eq!((st, p), (Status::Ok, vec![1]));
}

#[test]
fn update_abort_with_no_update_state_needs_no_restart_t_a1_80_t_a1_82() {
    // A1.8 (0074): UPDATE_ABORT with no UPDATE_BEGIN accepted since the start gets 0 with
    // restart needed 0, also in a trial image before confirmation, changes nothing and is
    // logged.
    for trial in [false, true] {
        let mut s = Server::new();
        let mut w = World::new();
        w.secret = Some([7; 32]);
        w.up.trial = trial;
        let (st, p) = authed(&mut w, &mut s, HOST, 10, Command::UpdateAbort, &[], 1000);
        assert_eq!((st, p), (Status::Ok, vec![0]), "trial {trial}");
        assert!(!w.up.began && w.up.received == 0, "nothing changed");
        // T-A1-80: the stager is not called (so no 10-minute restart starts), UPDATE_STATUS stays
        // idle, no effect (RX and the P2 session go on).
        assert_eq!(w.up.aborts, 0, "no abort reaches the stager: no 10-minute rule");
        assert_eq!(w.up.status().0, 0, "UPDATE_STATUS idle");
        assert!(s.take_effects().is_empty(), "no effect");
        // With no transfer, a malformed UPDATE_BLOCK, UPDATE_VERIFY or UPDATE_ACTIVATE gets 17.
        assert_eq!(authed(&mut w, &mut s, HOST, 12, Command::UpdateBlock, &[0; 3], 1_100).0, Status::Malformed, "trial {trial}");
        assert_eq!(authed(&mut w, &mut s, HOST, 14, Command::UpdateVerify, &[1], 1_200).0, Status::Malformed, "trial {trial}");
        assert_eq!(authed(&mut w, &mut s, HOST, 16, Command::UpdateActivate, &[0, 0], 1_300).0, Status::Malformed, "trial {trial}");
        let (_, log) = authed(&mut w, &mut s, HOST, 20, Command::ReadLog, &[0, 0, 0, 0], 2000);
        let log = String::from_utf8_lossy(&log);
        assert!(log.contains("update abort by 192.168.1.5:50000: no update state"), "logged: {log}");
        assert!(!log.contains("update aborted"), "not as the abort of an update");
    }
    // After an UPDATE_BEGIN it says a restart is needed.
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    assert_eq!(authed(&mut w, &mut s, HOST, 30, Command::UpdateBegin, &package(1300, 2), 3000).0, Status::Ok);
    let (st, p) = authed(&mut w, &mut s, HOST, 40, Command::UpdateAbort, &[], 4000);
    assert_eq!((st, p), (Status::Ok, vec![1]));
    // T-A1-82: a second abort gets 0 too (the stager's second abort has no effect and does not
    // delay its 10-minute rule: update tests refused_commands_and_a_second_abort_never_delay_the_restart).
    let (st, p) = authed(&mut w, &mut s, HOST, 50, Command::UpdateAbort, &[], 120_000);
    assert_eq!((st, p), (Status::Ok, vec![1]), "the second abort");
    assert_eq!(w.up.aborts, 2);
}

#[test]
fn t_b5_21_no_flash_work_while_armed() {
    use g7250_radio::mgmt::Effect;
    // B2.3 "Flash work" (0055): while armed or keyed, SET_FIRST_SECRET, CHANGE_SECRET and
    // SET_CALIBRATION get status 50 and write nothing; SET_CONFIG disarms first, then writes.
    let mut s = Server::new();
    let mut w = World::new();
    s.network_up(0);
    s.take_effects();
    w.armed = true;
    assert_eq!(w.call(&mut s, HOST, &req(1, Command::SetFirstSecret, &[7; 32]), 10).unwrap().1, Status::Armed);
    assert!(s.take_effects().is_empty());
    w.armed = false;
    assert_eq!(w.call(&mut s, HOST, &req(2, Command::SetFirstSecret, &[7; 32]), 20).unwrap().1, Status::Ok);
    w.secret = Some([7; 32]);
    s.take_effects();
    w.armed = true;
    assert_eq!(authed(&mut w, &mut s, HOST, 10, Command::ChangeSecret, &[9; 32], 100).0, Status::Armed);
    assert_eq!(authed(&mut w, &mut s, HOST, 20, Command::SetCalibration, &[0, 0, 0, 1, 0], 200).0, Status::Armed);
    assert!(s.take_effects().is_empty(), "no flash work while armed");
    // SET_CONFIG while armed: the disarm comes before the store write.
    use g7250_proto::mgmt::payload::Config;
    let mut b = [0u8; 256];
    let n = Config { max_tx_time_ms: Some(60_000), ..Default::default() }.encode(&mut b).unwrap();
    assert_eq!(authed(&mut w, &mut s, HOST, 30, Command::SetConfig, &b[..n], 300).0, Status::Ok);
    let e = s.take_effects();
    assert_eq!(e[0], Effect::DisarmForMaintenance);
    assert!(matches!(e[1], Effect::SetConfig(..)));
    // Unarmed: no disarm.
    w.armed = false;
    assert_eq!(authed(&mut w, &mut s, HOST, 40, Command::SetConfig, &b[..n], 400).0, Status::Ok);
    assert!(matches!(s.take_effects().as_slice(), [Effect::SetConfig(..)]));
    // An address change while armed: SESSION_CHANGED, not MAINTENANCE, before the store write;
    // the address is applied after the reply (A1.6 C-1; T-A1-30).
    w.armed = true;
    let n = Config { address_mode: Some(1), address: Some([192, 168, 1, 77]), netmask: Some([255, 255, 255, 0]), gateway: Some([192, 168, 1, 1]), ..Default::default() }.encode(&mut b).unwrap();
    assert_eq!(authed(&mut w, &mut s, HOST, 50, Command::SetConfig, &b[..n], 500).0, Status::Ok);
    let e = s.take_effects();
    assert_eq!(e[0], Effect::DisarmForAddressChange);
    assert!(matches!(e[1], Effect::SetConfig(..)));
    assert!(e.contains(&Effect::ApplyNetwork));
}

#[test]
fn t_b5_21_status_50_takes_its_place_in_the_a1_3_order() {
    // Table A1-3: ... 36, 35, 58, 57, 50, then the command-specific codes; 17 before all of them.
    let mut s = Server::new();
    let mut w = World::new();
    s.network_up(0);
    w.armed = true;
    // SET_FIRST_SECRET while armed: malformed 17 before 50.
    assert_eq!(w.call(&mut s, HOST, &req(1, Command::SetFirstSecret, &[7; 31]), 10).unwrap().1, Status::Malformed);
    // With a secret set (window closed): 36, not 50.
    w.secret = Some([7; 32]);
    assert_eq!(w.call(&mut s, HOST, &req(2, Command::SetFirstSecret, &[7; 32]), 20).unwrap().1, Status::FirstSecretClosed);
    // CHANGE_SECRET malformed while armed: 17.
    assert_eq!(authed(&mut w, &mut s, HOST, 10, Command::ChangeSecret, &[9; 31], 100).0, Status::Malformed);
    // SET_CALIBRATION during a P2 session while armed: 57, not 50; malformed: 17 first.
    w.p2 = true;
    assert_eq!(authed(&mut w, &mut s, HOST, 20, Command::SetCalibration, &[0, 0, 0, 1, 0], 200).0, Status::P2SessionRuns);
    assert_eq!(authed(&mut w, &mut s, HOST, 30, Command::SetCalibration, &[], 300).0, Status::Malformed);
    assert!(s.take_effects().iter().all(|e| !matches!(e, g7250_radio::mgmt::Effect::SetSecret(_) | g7250_radio::mgmt::Effect::SetCalibration(_))));
}

/// A SET_CALIBRATION payload: date, empty source, one entry (id, value of `vlen` declared, `v`).
fn cal(id: &[u8], vlen: u16, v: &[u8]) -> Vec<u8> {
    let mut p = vec![0, 0, 0, 1, 0, id.len() as u8];
    p.extend_from_slice(id);
    p.extend_from_slice(&vlen.to_be_bytes());
    p.extend_from_slice(v);
    p
}

#[test]
fn t_a1_75_malformed_payload_is_17_before_every_state_check_values_after_t_a1_63() {
    // A1.4 "Malformed payload" (0056): no size or structure gives 17 in the framing group, before
    // authentication and every state check; a value not allowed is command-specific, after them.
    let mut s = Server::new();
    let mut w = World::new();
    s.network_up(0);
    w.armed = true;
    w.p2 = true;
    // SET_FIRST_SECRET of 31 bytes: 17, armed and in a session, window open or closed.
    assert_eq!(w.call(&mut s, HOST, &req(1, Command::SetFirstSecret, &[7; 31]), 10).unwrap().1, Status::Malformed);
    w.secret = Some([7; 32]);
    assert_eq!(w.call(&mut s, HOST, &req(2, Command::SetFirstSecret, &[7; 31]), 20).unwrap().1, Status::Malformed);
    // SET_CALIBRATION with a TLV past the end: 17, also before authentication (no HMAC: 17, not 32).
    let past = cal(b"P-RF-2", 10, &[1]);
    assert_eq!(authed(&mut w, &mut s, HOST, 10, Command::SetCalibration, &past, 100).0, Status::Malformed);
    assert_eq!(w.call(&mut s, HOST, &req(3, Command::SetCalibration, &past), 150).unwrap().1, Status::Malformed);
    // Well formed, unknown parameter id: 57 in a session, 50 armed outside one, 48 otherwise.
    let unknown = cal(b"P-XX-9", 1, &[1]);
    assert_eq!(authed(&mut w, &mut s, HOST, 20, Command::SetCalibration, &unknown, 200).0, Status::P2SessionRuns);
    w.p2 = false;
    assert_eq!(authed(&mut w, &mut s, HOST, 30, Command::SetCalibration, &unknown, 300).0, Status::Armed);
    w.armed = false;
    let _ = s.take_effects();
    assert_eq!(authed(&mut w, &mut s, HOST, 40, Command::SetCalibration, &unknown, 400).0, Status::InvalidConfig);
    assert!(s.take_effects().is_empty(), "T-A1-63: an unknown id changes nothing (no store write)");
    // P-ATU-1, a board id since 0122 (b): 48 whatever its bytes; one of Table P-4 must decode
    // (0106): P-RF-2 of 1 byte is 48.
    assert_eq!(authed(&mut w, &mut s, HOST, 50, Command::SetCalibration, &cal(b"P-ATU-1", 1, &[1]), 500).0, Status::InvalidConfig);
    // Values that decode but are not allowed: SWITCH_LEVEL 3 is 48, UPDATE_ACTIVATE with the
    // foreign flag 56; a wrong size of either is 17.
    assert_eq!(authed(&mut w, &mut s, HOST, 60, Command::SwitchLevel, &[3], 600).0, Status::InvalidConfig);
    assert_eq!(authed(&mut w, &mut s, HOST, 70, Command::SwitchLevel, &[1, 1], 700).0, Status::Malformed);
    assert_eq!(authed(&mut w, &mut s, HOST, 80, Command::UpdateActivate, &[], 800).0, Status::Malformed);
    // (After the others, a second later: 20 replies per second per source, Table M-6.)
    assert_eq!(authed(&mut w, &mut s, HOST, 90, Command::SetCalibration, &cal(b"P-RF-2", 1, &[1]), 2_000).0, Status::InvalidConfig);
}

#[test]
fn t_a1_76_get_stats_has_ll_unprobed() {
    // 0057: the counter of link-local addresses used without a complete probe.
    let mut s = Server::new();
    let mut w = World::new();
    s.stats.ll_unprobed = 2;
    let r = w.call(&mut s, HOST, &req(1, Command::GetStats, &[]), 0).unwrap();
    let got: Vec<(String, u64)> = mgmt::payload::stats(&r.2).map(|e| e.unwrap()).map(|(n, v)| (String::from_utf8(n.to_vec()).unwrap(), v)).collect();
    assert!(got.contains(&("ll_unprobed".to_string(), 2)), "{got:?}");
}

#[test]
fn reasons_before_a_commanded_reset_0068_t_a1_91() {
    let last = |r: Reason| {
        let mut s = Server::new();
        s.log.push(1, format_args!("before"));
        r.log(&mut s.log.0, 77);
        let (a, b) = s.log.0.range();
        assert_eq!(a, 0, "sequence numbers start at 0");
        let e = s.log.0.entry(b - 1).unwrap();
        String::from_utf8(e.text().to_vec()).unwrap()
    };
    assert_eq!(last(Reason::Restart), "restart: restart");
    assert_eq!(last(Reason::FactoryReset), "restart: factory-reset");
    assert_eq!(last(Reason::Activated { slot: 2, version: 0x0001_0002 }), "restart: update-activated slot B 0.1.2");
    assert_eq!(last(Reason::UpdateAbandoned), "restart: update-abandoned");
    assert_eq!(last(Reason::TrialUnconfirmed), "restart: trial-unconfirmed");
    assert_eq!(last(Reason::Rollback(g7250_radio::mgmt::Rollback { from: (2, 0x0001_0002), to: (1, 0x0001_0001) })), "rollback commanded: slot B 0.1.2 to slot A 0.1.1");
}

#[test]
fn read_log_goes_on_over_a_reset_t_a1_34() {
    // The old run's last entry, the boot stage's lines, the new run: one sequence, no gap.
    use g7250_safety::logring::Ring;
    let mut s = Server::new();
    s.log.push(600_000, format_args!("update aborted by 192.168.1.5:50000"));
    Reason::UpdateAbandoned.log(&mut s.log.0, 600_700);
    let mem = s.log.0.into_memory();
    let (mut r, kept) = Ring::open(mem, false);
    assert!(kept);
    r.log(0, format_args!("start after software: log kept"));
    let mut s = Server::with_log(Ring::open(r.into_memory(), false).0);
    let mut w = World::new();
    s.log.push(6_000, format_args!("new run"));
    let log = w.call(&mut s, HOST, &req(1, Command::ReadLog, &[0, 0, 0, 0]), 7_000).unwrap().2;
    let e: Vec<_> = mgmt::payload::log_entries(&log).map(|e| e.unwrap()).map(|e| (e.seq, e.uptime_ms, String::from_utf8(e.text.to_vec()).unwrap())).collect();
    assert_eq!(
        e,
        [
            (0, 600_000, "update aborted by 192.168.1.5:50000".to_string()),
            (1, 600_700, "restart: update-abandoned".to_string()),
            (2, 0, "start after software: log kept".to_string()),
            (3, 6_000, "new run".to_string()),
        ]
    );
    // From a sequence number on.
    let log = w.call(&mut s, HOST, &req(2, Command::ReadLog, &[0, 0, 0, 3]), 8_000).unwrap().2;
    assert_eq!(mgmt::payload::log_entries(&log).count(), 1);
}

#[test]
fn store_full_64_is_logged_and_a_repeat_gets_it_again() {
    // 0067 addendum, T-A1-88: 64 from the updater; a repeat with the same id is answered from the
    // stored reply; a new request is a new try.
    assert_eq!(Status::from_u16(64), Some(Status::RoomMade));
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    assert_eq!(authed(&mut w, &mut s, HOST, 10, Command::UpdateBegin, &package(1300, 2), 0).0, Status::Ok);
    w.up.full = true;
    let ch = w.call(&mut s, HOST, &req(20, Command::GetChallenge, &[]), 1000).unwrap().2;
    let ch: [u8; 16] = ch.try_into().unwrap();
    let mut b = [0u8; 1000];
    let n = mgmt::build_request(&mut b, 21, Command::UpdateBlock, &block(0, &[0; 512]), Some((w.secret.as_ref().unwrap(), &ch))).unwrap();
    assert_eq!(w.call(&mut s, HOST, &b[..n], 1001).unwrap().1, Status::RoomMade);
    assert_eq!(w.call(&mut s, HOST, &b[..n], 1500).unwrap().1, Status::RoomMade, "a repeat: the stored 64");
    assert_eq!(authed(&mut w, &mut s, HOST, 30, Command::UpdateBlock, &block(0, &[0; 512]), 2000).0, Status::Ok, "a new request");
    let log = w.call(&mut s, HOST, &req(40, Command::ReadLog, &[0, 0, 0, 0]), 3000).unwrap().2;
    let e: Vec<_> = mgmt::payload::log_entries(&log).map(|e| String::from_utf8(e.unwrap().text.to_vec()).unwrap()).collect();
    assert_eq!(e.iter().filter(|t| *t == "store: room made (update)").count(), 1, "{e:?}");
}

/// T-A1-87 (radio part): while C-3 is lost, a SET_CONFIG of some C-3 items gets 48 and changes
/// nothing; with no calibration set a write of every C-3 item gets 62, one without tags 9 and 10
/// gets 48; a write with no C-3 item is stored as usual. The effect says whether a C-3 item was
/// written, for the compaction of 0072 point 1.
#[test]
fn c3_lost_ends_only_with_every_item_0072() {
    use g7250_radio::mgmt::Effect;
    use g7250_proto::mgmt::payload::Config;
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    let enc = |c: &Config| {
        let mut b = [0u8; 256];
        let n = c.encode(&mut b).unwrap();
        b[..n].to_vec()
    };
    let bands = g7250_radio::record::TX_BANDS.len();
    let all_but_calibrated = Config { max_tx_time_ms: Some(60_000), band_limit: core::array::from_fn(|i| (i < bands).then_some(0)), ..Default::default() };
    let every = Config { swr_s2_x100: Some(200), pa_temp_t3: Some(700), ..all_but_calibrated };
    let one_band = Config { band_limit: core::array::from_fn(|i| (i == 0).then_some(500)), ..Default::default() };
    let c1 = Config { default_level: Some(1), ..Default::default() };
    // Not lost: a C-3 item is flagged, a C-1 write is not.
    let mut k = 0u32;
    let mut send = |w: &mut World, s: &mut Server, c: &Config| {
        k += 1;
        let r = authed(w, s, HOST, 10 * k, Command::SetConfig, &enc(c), 1000 * k as u64).0;
        (r, s.take_effects())
    };
    let (st, fx) = send(&mut w, &mut s, &one_band);
    assert_eq!(st, Status::Ok);
    assert!(matches!(fx.as_slice(), [Effect::SetConfig(_, true)]), "{fx:?}");
    let (st, fx) = send(&mut w, &mut s, &c1);
    assert_eq!(st, Status::Ok);
    assert!(matches!(fx.as_slice(), [Effect::SetConfig(_, false)]), "{fx:?}");
    // Lost.
    w.c3_lost = true;
    // Without S2 and T3 in the build every C-3 item cannot be written (62); with them it ends the
    // lost state, which this test does not go on to.
    let every_status = if g7250_radio::calset::build_s2_t3().is_some() { None } else { Some(Status::NeedsCalibration) };
    for (c, want) in [(&one_band, Some(Status::InvalidConfig)), (&all_but_calibrated, Some(Status::InvalidConfig)), (&every, every_status)] {
        let Some(want) = want else { continue };
        let (st, fx) = send(&mut w, &mut s, c);
        assert_eq!(st, want, "{c:?}");
        assert!(fx.is_empty(), "changes nothing");
    }
    let (st, fx) = send(&mut w, &mut s, &c1);
    assert_eq!(st, Status::Ok);
    assert!(matches!(fx.as_slice(), [Effect::SetConfig(_, false)]), "{fx:?}");
}

/// A1.6 "Lost" (0072): the write that ends the lost state is "a loosening toward the built-in
/// values ... logged as A1.6 C-3 says": its old values are the ones reported while lost, 0 W for
/// every band. In this build that write always gets 62 first (S2 and T3 need the calibration
/// set), so the entries are checked from the reported values with the 62 out of the way: a write
/// of every band and the TX time against the lost report.
#[test]
fn the_write_that_ends_the_lost_state_logs_each_band_from_0_w_0072() {
    use g7250_proto::mgmt::payload::Config;
    let enc = |c: &Config| {
        let mut b = [0u8; 256];
        let n = c.encode(&mut b).unwrap();
        b[..n].to_vec()
    };
    let bands = g7250_radio::record::TX_BANDS.len();
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    // GET_CONFIG while lost: every band 0 W, the TX time built-in (board mgmt_init merged_config).
    let lost = Config { max_tx_time_ms: Some(300_000), band_limit: core::array::from_fn(|i| (i < bands).then_some(0)), ..Config::factory() };
    w.config = enc(&lost);
    let new = Config { max_tx_time_ms: Some(300_000), band_limit: core::array::from_fn(|i| (i < bands).then_some(if i == bands - 1 { 0 } else { 900 })), ..Default::default() };
    assert_eq!(authed(&mut w, &mut s, HOST, 10, Command::SetConfig, &enc(&new), 1000).0, Status::Ok);
    let log = w.call(&mut s, HOST, &req(20, Command::ReadLog, &[0, 0, 0, 0]), 2000).unwrap().2;
    let e: Vec<_> = mgmt::payload::log_entries(&log).map(|e| String::from_utf8(e.unwrap().text.to_vec()).unwrap()).collect();
    let loose: Vec<_> = e.iter().filter(|t| t.starts_with("C-3 loosened")).cloned().collect();
    let want: Vec<_> = (0..bands - 1).map(|i| format!("C-3 loosened: band_limit[{i}] 0 -> 900 by 192.168.1.5:50000")).collect();
    assert_eq!(loose, want, "the 50 MHz band stays at 0 W: no loosening");
}

/// T-A1-95 (management part): GET_STATS lists every name of Table M-6 first, in table order,
/// each at 0 on a fresh start, then the firmware's own, all in one reply of at most 1400 bytes;
/// the excess of 25 requests in one second from one source is counted in mg_rate_drop and
/// drop_7251, not in mg_cap_drop (T-A1-26; 0074).
#[test]
fn get_stats_lists_table_m6_first_t_a1_95() {
    const M6: [&str; 48] = [
        "mg_not_request", "mg_rate_drop", "mg_cap_drop", "mg_auth_required", "disc_rate_drop", "disc_src1024", "setip_ignored", "gen1024_ignored", "cap_rate_drop", "notowner_drop", "reg7250_drop", "takeovers", "icmp_unreach", "hp_rx", "hp_stale", "hp_resync", "hp_release", "gap_1027", "gap_1029", "duc_foreign", "duc_not_tx", "duc_cw_drop", "duc_fifo_drop", "rx_lost", "rx_late", "cw_speed_clamped", "cw_hang_clamped", "ll_unprobed", "drop_1024", "drop_1025", "drop_1026", "drop_1027", "drop_1029", "drop_7250", "drop_7251", "fault_2", "fault_3", "fault_9", "fault_10", "fault_16", "fault_17", "fault_18", "fault_19", "reset_unknown", "reset_software", "reset_watchdog", "reset_pin", "trip_count",
    ];
    let stats = |w: &mut World, s: &mut Server, id: u32, now: u64| {
        let r = w.call(s, HOST, &req(id, Command::GetStats, &[]), now).unwrap();
        assert!(mgmt::HEADER_LEN + r.2.len() <= 1400);
        mgmt::payload::stats(&r.2).map(|e| e.unwrap()).map(|(n, v)| (String::from_utf8(n.to_vec()).unwrap(), v)).collect::<Vec<_>>()
    };
    let mut s = Server::new();
    let mut w = World::new();
    let got = stats(&mut w, &mut s, 1, 0);
    let names: Vec<&str> = got.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(&names[..48], &M6[..], "Table M-6 first, in its order");
    assert!(got[..48].iter().all(|(n, v)| *v == 0 && n.len() <= 16), "{got:?}");
    assert!(names.len() > 48, "the firmware's own after them");
    assert_eq!(names[48], "hp_gap_max_us", "the 1027 read gap first after them, so it always fits (0054)");
    assert_eq!(names[49], "hp_gap_beside_us", "the gap beside a DUC stream right after it (0143)");
    assert!(!names[48..].iter().any(|n| M6.contains(n)), "no name twice");
    // Every name, the firmware's own too, at most 16 ASCII characters (Table M-1 GET_STATS).
    let long: Vec<_> = names.iter().filter(|n| n.len() > 16 || !n.is_ascii()).collect();
    assert!(long.is_empty(), "{long:?}");
    for n in g7250_radio::mgmt::STEP_NAMES {
        assert!(n.len() <= 16, "{}", String::from_utf8_lossy(n));
    }
    let answered = (0..25u32).filter(|i| w.call(&mut s, HOST, &req(100 + i, Command::Identify, &[]), 2000 + 10 * *i as u64).is_some()).count() as u64;
    assert!(answered < 25);
    let got = stats(&mut w, &mut s, 200, 5000);
    let v = |n: &str| got.iter().find(|(k, _)| k == n).unwrap().1;
    assert_eq!((v("mg_rate_drop"), v("drop_7251"), v("mg_cap_drop")), (25 - answered, 25 - answered, 0));
}

/// GET_STATS lists every name the firmware lists (Table M-6, then OWN_NAMES), and leaves at least
/// STATS_ROOM_FREE bytes of A1.4's 1400 free, so a new Table M-6 name fails here instead of
/// pushing an entry out of the reply; the step maxima and the per-second loads are on the console's
/// load line, not in the reply (openg7250, 10 Dec: up to d1b59d7d 14 entries never fit).
#[test]
fn get_stats_lists_every_name_with_room_to_spare_and_the_load_line_has_the_rest() {
    use g7250_radio::mgmt::{LOAD_NAMES, LoadReport, OWN_NAMES, PASS_NAMES, STATS_ROOM_FREE, STEP_NAMES};
    let mut s = Server::new();
    let mut w = World::new();
    // Every counter at its largest: the entries are fixed size (name length, name, u64), so the
    // values change nothing, but this is the worst case asked for.
    s.stats.hp_gap_max_us = u64::MAX;
    s.stats.console_dropped = u64::MAX;
    s.stats.drdy_gap_max_us = u64::MAX;
    s.stats.wdg_gap_max_ms = u64::MAX;
    s.stats.steps = [u64::MAX; g7250_radio::mgmt::STEPS];
    s.stats.wakes_per_s = [u64::MAX; g7250_radio::mgmt::LOADS];
    s.stats.busy_us_per_s = [u64::MAX; g7250_radio::mgmt::LOADS];
    s.stats.pass_per_s = [u64::MAX; g7250_radio::mgmt::PASSES];
    let r = w.call(&mut s, HOST, &req(1, Command::GetStats, &[]), 0).unwrap();
    let names: Vec<Vec<u8>> = mgmt::payload::stats(&r.2).map(|e| e.unwrap().0.to_vec()).collect();
    let listed: Vec<Vec<u8>> = s.stats.table_m6().iter().map(|(n, _)| n.to_vec()).chain(OWN_NAMES.iter().map(|n| n.to_vec())).collect();
    assert_eq!(names, listed, "every name the firmware lists, in order, none left out");
    assert_eq!(names.len(), 48 + OWN_NAMES.len());
    let len = mgmt::HEADER_LEN + r.2.len();
    assert!(len + STATS_ROOM_FREE <= mgmt::MAX_REPLY, "{len} bytes leave fewer than {STATS_ROOM_FREE} of {} free", mgmt::MAX_REPLY);
    assert_eq!(r.2.len(), listed.iter().map(|n| 1 + n.len() + 8).sum::<usize>());
    for n in STEP_NAMES.iter().chain(LOAD_NAMES.iter()).chain(PASS_NAMES.iter()) {
        assert!(!names.iter().any(|k| k == n), "{} is on the console, not in GET_STATS", String::from_utf8_lossy(n));
    }
    // The console's load line: every step maximum and per-second load, name=value.
    s.stats.steps[0] = 123;
    s.stats.wakes_per_s[1] = 7;
    s.stats.busy_us_per_s[4] = 456;
    s.stats.pass_per_s[2] = 789;
    s.stats.wakes_per_s[5] = 3200;
    s.stats.busy_us_per_s[5] = 260_000;
    s.stats.pass_per_s[7] = 24_000;
    s.stats.pass_per_s[8] = 31;
    s.stats.pass_per_s[9] = 1_155_200;
    s.stats.pass_per_s[10] = 140_000;
    s.stats.pass_per_s[11] = 950_000;
    s.stats.pass_per_s[12] = 48_000;
    s.stats.pass_per_s[13] = 1_020_700;
    s.stats.pass_per_s[14] = 12;
    let line = format!("{}", LoadReport(&s.stats));
    assert!(line.starts_with("load "), "{line}");
    for n in STEP_NAMES.iter().chain(LOAD_NAMES.iter()).chain(PASS_NAMES.iter()) {
        let n = String::from_utf8_lossy(n);
        assert_eq!(line.matches(&format!(" {n}=")).count(), 1, "{n} once in: {line}");
    }
    for (n, v) in [("step_tick_us", 123u64), ("wake_txpath_ps", 7), ("busy_main_us_ps", 456), ("ddc0_slots_ps", 789), ("wake_exti_ps", 3200), ("busy_exti_us_ps", 260_000), ("duc_lock_us_ps", 24_000), ("duc_lock_max_us", 31), ("spi_bytes_ps", 1_155_200), ("status_keyed_us_ps", 140_000), ("pass_us_ps", 950_000), ("drdy_serves_ps", 48_000), ("window_us", 1_020_700), ("drdy_shed_ps", 12)] {
        assert!(line.contains(&format!(" {n}={v}")), "{n}={v} in: {line}");
    }
    // At its longest (every value u64::MAX) it fits the console's 2048-byte ring with room.
    s.stats.steps = [u64::MAX; g7250_radio::mgmt::STEPS];
    s.stats.wakes_per_s = [u64::MAX; g7250_radio::mgmt::LOADS];
    s.stats.busy_us_per_s = [u64::MAX; g7250_radio::mgmt::LOADS];
    s.stats.pass_per_s = [u64::MAX; g7250_radio::mgmt::PASSES];
    s.stats.hp_gap_max_us = u64::MAX;
    s.stats.hp_gap_duc_max_us = u64::MAX;
    s.stats.chip_long_polls = u64::MAX;
    s.stats.spi_dma_stuck = u64::MAX;
    s.stats.limits_gap_max_us = u64::MAX;
    // Under 1300 bytes of the console's 2048-byte ring (step_ticksnd_us and step_mghandle_us,
    // emu's T-B10-55 run on 1c2f46b2, took it past 1024; step_slot_us and step_catchup_us, emu's
    // prove55 53 ms busy pass, to 1116; the two 1027 gaps, openg7250's (A), to about 1190;
    // step_tickkey_us and step_ticklim_us, the tick's parts, to about 1263; step_ducproc_us and
    // step_stkeyed_us to about 1337, under 1400 of the 2048-byte ring, with every figure at
    // u64::MAX; wake_exti_ps and busy_exti_us_ps, openg7250's P0, to about 1412; duc_lock_us_ps and
    // duc_lock_max_us, the DUC push's time with interrupts off, to about 1485, under 1500;
    // chip_long_polls, keyed 48's P3, to about 1522: the bound raised to 1600 (gate's O1 on
    // f7a89436's set: the next load-line field raises it and says so), still well inside the ring;
    // spi_bytes_ps, status_keyed_us_ps and pass_us_ps, keyed 48's P4-b, to about 1628: the bound
    // raised to 1700, as gate's O1 asks, under 2048 still; drdy_serves_ps, keyed 48's M3, to
    // about 1664: the bound raised to 1750; window_us, gate on emu's T-B10-58 run on 943d0290, to
    // about 1695: the bound raised to 1770; spi_dma_stuck, emu's b609d hang (openg7250's go), to
    // about 1730: the bound raised to 1800; drdy_shed_ps, DL1 (spec ba97dbad), to about 1765: the
    // bound raised to 1830; limits_gap_max_us, gate on the net-task sections, to about 1804,
    // under it).
    let line = format!("net: {}", LoadReport(&s.stats));
    assert!(line.len() < 1830, "{}", line.len());
    // The net task's buffer for the line formatted in parts holds it (0152 (a); net.rs load_line).
    assert!(line.len() <= g7250_radio::mgmt::LOAD_LINE_MAX, "{}", line.len());
    assert!(line.len() > 1750, "the bound follows the line: {}", line.len());
    assert!(line.ends_with(" hp_gap_max_us=18446744073709551615 hp_gap_beside_us=18446744073709551615 chip_long_polls=18446744073709551615 spi_dma_stuck=18446744073709551615 limits_gap_max_us=18446744073709551615"));
    assert!(line.contains(" step_slot_us=18446744073709551615 step_catchup_us=18446744073709551615 "));
}

#[test]
fn the_load_line_is_printed_at_start_then_every_60_s_and_every_10_s_while_ddc0_streams() {
    // openg7250, 12 Dec: a trial stream of 15 s must show busy_net_us_ps on the console.
    use g7250_radio::mgmt::{load_report_due, LOAD_REPORT_MS, LOAD_REPORT_STREAMING_MS};
    assert_eq!((LOAD_REPORT_MS, LOAD_REPORT_STREAMING_MS), (60_000, 10_000));
    assert!(load_report_due(None, 0, false), "once at start");
    assert!(load_report_due(None, 0, true));
    assert!(!load_report_due(Some(1_000), 60_999, false), "not before 60 s");
    assert!(load_report_due(Some(1_000), 61_000, false), "at 60 s");
    assert!(!load_report_due(Some(1_000), 10_999, true), "streaming: not before 10 s");
    assert!(load_report_due(Some(1_000), 11_000, true), "streaming: at 10 s");
    // A stream that starts 30 s into a 60 s period: its line within 10 s of the last one, at once
    // here (the period is taken at each check).
    assert!(load_report_due(Some(1_000), 31_000, true));
    // A 15 s stream from a line at 13.5 s: lines at 23.5 s and 33.5 s at the latest.
    let mut last = Some(13_500u64);
    let mut lines = vec![];
    for t in (13_600..=31_000u64).step_by(100) {
        if load_report_due(last, t, true) {
            lines.push(t);
            last = Some(t);
        }
    }
    assert_eq!(lines, vec![23_500], "every 10 s while streaming");
    assert!(!load_report_due(Some(u64::MAX - 5), u64::MAX - 1, true), "no wrap at the end of time: due saturates");
}

/// Keyed 48's (b') (openg7250's go): a load line at every roll whose window saw the radio
/// transmitting, the first roll after the unkey included, never two for one roll; unkeyed, the
/// 10 s and 60 s periods alone, as before.
#[test]
fn a_load_line_comes_at_every_roll_while_keyed_and_the_first_after_the_unkey_b() {
    use g7250_radio::mgmt::{load_report_due, KeyedLines};
    // The net task's tails every 10 ms, the main task's roll every 1000 ms (the count t / 1000),
    // DDC0 streaming; keyed from 12.5 s to 14.3 s (1.8 s, as emu's T-B10-58 stretch).
    let run = |key_from: u64, key_to: u64| {
        let (mut last, mut k, mut lines) = (None, KeyedLines::new(), vec![]);
        for t in (0..=40_000u64).step_by(10) {
            let roll = (t / 1000) as u32;
            let tx = (key_from..key_to).contains(&t);
            let keyed_due = k.due(tx, roll);
            if keyed_due || load_report_due(last, t, true) {
                last = Some(t);
                k.printed(tx, roll);
                lines.push(t);
            }
        }
        lines
    };
    // Start, 10 s, then the rolls closing the windows 12-13, 13-14 and 14-15 s (the last one the
    // first after the unkey); the 10 s period goes on from the last line.
    assert_eq!(run(12_500, 14_300), vec![0, 10_000, 13_000, 14_000, 15_000, 25_000, 35_000]);
    // Never keyed: the periods alone.
    assert_eq!(run(u64::MAX, u64::MAX), vec![0, 10_000, 20_000, 30_000, 40_000]);
    // A key inside one window (12.2 to 12.6 s): the roll closing it only, once.
    assert_eq!(run(12_200, 12_600), vec![0, 10_000, 13_000, 23_000, 33_000]);
    // A key that starts on a roll: no line for the window before it.
    let mut k = KeyedLines::new();
    assert!(!k.due(false, 7));
    assert!(!k.due(true, 8), "the window 7-8 s ended before the key");
    assert!(k.due(true, 9));
    k.printed(true, 9);
    assert!(!k.due(true, 9), "never two lines for one roll");
    assert!(!k.due(false, 9));
    assert!(k.due(false, 10), "the first roll after the unkey");
    k.printed(false, 10);
    assert!(!k.due(false, 11), "then none while unkeyed");
}

/// Decision 0130: rx_lost and rx_late are names of Table M-6, right after duc_fifo_drop, and
/// GET_STATS reports the values the board copies in (B11.7; HIS 80 F4-Q6).
#[test]
fn get_stats_reports_rx_lost_and_rx_late_after_duc_fifo_drop_0130() {
    let mut s = Server::new();
    s.stats.duc_fifo_drop = 3;
    s.stats.rx_lost = 7;
    s.stats.rx_late = 2;
    let t = s.stats.table_m6();
    let at = t.iter().position(|(n, _)| *n == b"duc_fifo_drop").unwrap();
    assert_eq!(&t[at..at + 3], &[(&b"duc_fifo_drop"[..], 3), (&b"rx_lost"[..], 7), (&b"rx_late"[..], 2)]);
    let mut w = World::new();
    let r = w.call(&mut s, HOST, &req(1, Command::GetStats, &[]), 0).unwrap();
    let got: Vec<(Vec<u8>, u64)> = mgmt::payload::stats(&r.2).map(|e| e.unwrap()).map(|(n, v)| (n.to_vec(), v)).collect();
    assert!(got.contains(&(b"rx_lost".to_vec(), 7)) && got.contains(&(b"rx_late".to_vec(), 2)), "{got:?}");
}

/// Every reason line this firmware writes before a commanded reset is one the boot stage takes as
/// a commanded reset (A3.6 "Evidence at the next start"; 0078).
#[test]
fn every_reason_is_a_reason_line_0078() {
    let reasons = [
        Reason::Restart,
        Reason::FactoryReset,
        Reason::Activated { slot: 2, version: 0x0001_0002 },
        Reason::Activated { slot: 1, version: 0x0001_0001 },
        Reason::UpdateAbandoned,
        Reason::TrialUnconfirmed,
        Reason::Rollback(g7250_radio::mgmt::Rollback { from: (2, 0x0001_0002), to: (1, 0x0001_0001) }),
    ];
    for r in reasons {
        let mut s = Server::new();
        r.log(&mut s.log.0, 1);
        let (_, b) = s.log.0.range();
        let e = s.log.0.entry(b - 1).unwrap();
        assert!(g7250_safety::kept::is_reason_line(e.text()), "{r:?}: {}", String::from_utf8_lossy(e.text()));
    }
}

fn log_texts(w: &mut World, s: &mut Server, now: u64) -> Vec<String> {
    let log = w.call(s, HOST, &req(9_000, Command::ReadLog, &[0, 0, 0, 0]), now).unwrap().2;
    mgmt::payload::log_entries(&log).map(|e| String::from_utf8(e.unwrap().text.to_vec()).unwrap()).collect()
}

#[test]
fn factory_reset_is_executed_once_logged_and_blocks_the_other_resets() {
    // A1.9: one commanded reset at a time; a RESTART after it gets 1, the other resets 35.
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    s.take_effects();
    assert_eq!(authed(&mut w, &mut s, HOST, 10, Command::FactoryReset, &[], 1000).0, Status::Ok);
    assert_eq!(s.take_effects().as_slice(), &[Effect::FactoryReset]);
    assert!(log_texts(&mut w, &mut s, 1100).iter().any(|t| t == "FACTORY_RESET by 192.168.1.5:50000"));
    assert_eq!(authed(&mut w, &mut s, HOST, 20, Command::Restart, &[], 1200).0, Status::InProgress);
    assert_eq!(authed(&mut w, &mut s, HOST, 30, Command::FactoryReset, &[], 1300).0, Status::Busy);
    assert_eq!(authed(&mut w, &mut s, HOST, 40, Command::Rollback, &[], 1400).0, Status::Busy);
    assert!(s.take_effects().is_empty(), "nothing else executed");
}

/// A second host on the subnet.
const HOST2: ([u8; 4], u16) = ([192, 168, 1, 6], 50001);

/// An authenticated request's bytes, to send again as a repeat (A1.4).
fn authed_bytes(w: &mut World, s: &mut Server, src: ([u8; 4], u16), id: u32, cmd: Command, now: u64) -> Vec<u8> {
    let ch = w.call(s, src, &req(id, Command::GetChallenge, &[]), now).unwrap().2;
    let ch: [u8; 16] = ch.try_into().unwrap();
    let mut b = [0u8; 1000];
    let n = mgmt::build_request(&mut b, id + 1, cmd, &[], Some((w.secret.as_ref().unwrap(), &ch))).unwrap();
    b[..n].to_vec()
}

#[test]
fn the_wait_for_rf_gone_replies_at_rf_gone_and_refuses_at_t_reset_wait_t_a1_29_t_a1_36() {
    // A1.9 step 2: RF gone at any time within the wait gives the reply; the bound, 2 s from the
    // unkey (or the receipt), with RF still present refuses with 59.
    use g7250_radio::mgmt::{reset_wait, ResetWait, T_RESET_WAIT_MS};
    assert_eq!(T_RESET_WAIT_MS, 2_000);
    assert_eq!(reset_wait(100, 100, true), ResetWait::Reply, "not keyed: RF gone at once");
    assert_eq!(reset_wait(100, 100, false), ResetWait::Wait);
    assert_eq!(reset_wait(100, 2_099, false), ResetWait::Wait, "1 ms before the bound");
    assert_eq!(reset_wait(100, 2_099, true), ResetWait::Reply);
    assert_eq!(reset_wait(100, 2_100, false), ResetWait::Refuse, "at the bound");
    assert_eq!(reset_wait(100, 2_100, true), ResetWait::Reply, "RF gone wins at the bound too");
    assert_eq!(reset_wait(100, 50, false), ResetWait::Wait, "a clock before the start never refuses");
}

#[test]
fn a_reset_reply_held_for_rf_gone_answers_a_repeat_with_1_then_goes_out_with_status_0_t_a1_49_t_a1_51() {
    // A1.9 steps 2-3 (G1): the reply of an accepted RESTART waits until RF is gone; a repeat of
    // it meanwhile gets 1, not stored; a second reset 1 or 35; at RF gone the stored reply (0)
    // goes out, and a repeat from then on gets it.
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    let r = authed_bytes(&mut w, &mut s, HOST, 10, Command::Restart, 1000);
    assert_eq!(w.call(&mut s, HOST, &r, 1001).unwrap().1, Status::Ok, "built, not yet sent");
    s.hold_reset_reply(HOST);
    assert!(s.reset_held());
    assert_eq!(w.call(&mut s, HOST, &r, 1100).unwrap().1, Status::InProgress, "a repeat during the wait");
    assert_eq!(w.call(&mut s, HOST, &r, 1200).unwrap().1, Status::InProgress, "not stored: again 1");
    assert_eq!(authed(&mut w, &mut s, HOST2, 20, Command::Restart, &[], 1300).0, Status::InProgress, "a second RESTART");
    assert_eq!(authed(&mut w, &mut s, HOST2, 30, Command::FactoryReset, &[], 1400).0, Status::Busy);
    let mut out = [0u8; mgmt::MAX_REPLY];
    let (to, n) = s.release_reset_reply(&mut out).unwrap();
    assert_eq!(to, HOST);
    let rep = mgmt::parse_reply(&out[..n]).unwrap();
    assert_eq!((rep.status, rep.header.request_id), (Some(Status::Ok), 11));
    assert!(!s.reset_held());
    assert_eq!(w.call(&mut s, HOST, &r, 1500).unwrap().1, Status::Ok, "a repeat after step 3: the stored reply");
    assert_eq!(authed(&mut w, &mut s, HOST2, 40, Command::Restart, &[], 1600).0, Status::InProgress, "the reset still under way");
    assert!(s.release_reset_reply(&mut out).is_none(), "released once");
}

#[test]
fn a_reset_refused_for_rf_present_answers_59_stores_it_and_ends_the_reset_t_a1_36_t_a1_41_t_a1_51() {
    // A1.9 "RF not gone" (G2; 0022 §59): no reset; the reply is 59, also for a repeat (§87
    // item 3); the reset is no longer under way, so a later commanded reset is executed (and
    // follows the same rule), logged; a FACTORY_RESET refused changes nothing of Table A1-4 (the
    // board resets nothing, its effect is not carried out).
    for cmd in [Command::Restart, Command::FactoryReset] {
        let mut s = Server::new();
        let mut w = World::new();
        w.secret = Some([7; 32]);
        let r = authed_bytes(&mut w, &mut s, HOST, 10, cmd, 1000);
        assert_eq!(w.call(&mut s, HOST, &r, 1001).unwrap().1, Status::Ok);
        s.take_effects();
        s.hold_reset_reply(HOST);
        assert_eq!(authed(&mut w, &mut s, HOST2, 20, Command::Restart, &[], 1500).0, Status::InProgress, "{cmd:?}: under way");
        let mut out = [0u8; mgmt::MAX_REPLY];
        let (to, n) = s.refuse_reset(3001, &mut out).unwrap();
        assert_eq!(to, HOST);
        let rep = mgmt::parse_reply(&out[..n]).unwrap();
        assert_eq!((rep.status, rep.payload.len(), rep.header.request_id), (Some(Status::RfPresent), 0, 11), "{cmd:?}");
        assert!(!s.reset_held());
        assert_eq!(w.call(&mut s, HOST, &r, 3100).unwrap().1, Status::RfPresent, "{cmd:?}: its repeat gets 59");
        assert!(log_texts(&mut w, &mut s, 3200).iter().any(|t| t == "reset refused: RF present"), "{cmd:?}");
        // HOST2's RESTART, answered 1 and not stored, retried: a new commanded reset, executed.
        assert_eq!(authed(&mut w, &mut s, HOST2, 50, Command::Restart, &[], 3300).0, Status::Ok, "{cmd:?}: a new reset");
        assert_eq!(s.take_effects().as_slice(), &[Effect::Restart(g7250_radio::mgmt::Reason::Restart)]);
        assert!(s.refuse_reset(3400, &mut out).is_none(), "{cmd:?}: nothing held");
    }
}

#[test]
fn rf_counts_as_gone_for_a_reset_only_with_nothing_keyed_or_under_way_b1() {
    // fw-m2's B1 on 18f98451: an arm and a PTT edge read during the wait can start a key after
    // the unkey; RF is not gone while a key sequence runs or anything is keyed.
    use g7250_radio::mgmt::rf_gone_for_reset;
    assert!(rf_gone_for_reset(false, false, false, false));
    for i in 0..4 {
        let f = |k: usize| i == k;
        assert!(!rf_gone_for_reset(f(0), f(1), f(2), f(3)), "only input {i} set");
    }
}

#[test]
fn arms_get_maintenance_from_a_commanded_resets_acceptance_until_its_59_976e69e1() {
    // spec 976e69e1 (A1.9; fw-m2's B1): from the acceptance of a commanded reset until the reset
    // or its 59, an arm request is rejected with MAINTENANCE (Table A3-1 event 11); after the 59
    // the fault state rejects it (IN_FAULT), not this rule.
    use g7250_radio::mgmt::arm_maintenance;
    assert!(!arm_maintenance(false, false, false));
    assert!(arm_maintenance(true, false, false) && arm_maintenance(false, true, false) && arm_maintenance(false, false, true));
    for cmd in [Command::Restart, Command::FactoryReset] {
        let mut s = Server::new();
        let mut w = World::new();
        w.secret = Some([7; 32]);
        assert!(!s.reset_under_way());
        assert_eq!(authed(&mut w, &mut s, HOST, 10, cmd, &[], 1000).0, Status::Ok);
        assert!(s.reset_under_way(), "{cmd:?}: from its acceptance");
        s.hold_reset_reply(HOST);
        assert!(s.reset_under_way(), "{cmd:?}: during the wait");
        let mut out = [0u8; mgmt::MAX_REPLY];
        s.refuse_reset(3001, &mut out).unwrap();
        assert!(!s.reset_under_way(), "{cmd:?}: not after its 59");
    }
    // The TX core rejects the arm with MAINTENANCE when the board says so.
    use g7250_safety::tx::{ArmContext, ArmOutcome, ArmReject, Refusal, RfActuator, TxCore, ARM_MAGIC, MEASURED};
    struct NoRf;
    impl RfActuator for NoRf {
        fn unkey(&mut self) {}
    }
    let mut tx = TxCore::new(1, &MEASURED);
    let a = ArmContext { run: true, watchdog_ok: true, level1_active: true, mode_class_declared: true, maintenance: arm_maintenance(false, false, true), ..Default::default() };
    let v = tx.token() ^ ARM_MAGIC;
    assert_eq!(tx.write_tx_arm(v, &a, &mut NoRf), ArmOutcome::Rejected(Refusal::Arm(ArmReject::Maintenance)));
}

#[test]
fn a_refusal_after_the_reply_went_out_ends_the_reset_with_no_reply_b1() {
    // fw-m2's B1: the reply (0) went out at RF gone, a key came after it, and RF is still there at
    // the bound: no reset, no second reply, the reset no longer under way, logged.
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    let r = authed_bytes(&mut w, &mut s, HOST, 10, Command::Restart, 1000);
    assert_eq!(w.call(&mut s, HOST, &r, 1001).unwrap().1, Status::Ok);
    s.take_effects();
    s.hold_reset_reply(HOST);
    let mut out = [0u8; mgmt::MAX_REPLY];
    assert!(s.release_reset_reply(&mut out).is_some());
    assert_eq!(authed(&mut w, &mut s, HOST2, 20, Command::Restart, &[], 1500).0, Status::InProgress, "still under way");
    assert!(s.refuse_reset(4000, &mut out).is_none(), "no reply held: none sent");
    assert_eq!(w.call(&mut s, HOST, &r, 4100).unwrap().1, Status::Ok, "the stored reply stays the 0 that went out");
    assert!(log_texts(&mut w, &mut s, 4200).iter().any(|t| t == "reset refused: RF present"));
    assert_eq!(authed(&mut w, &mut s, HOST2, 30, Command::Restart, &[], 4300).0, Status::Ok, "a new reset is executed");
}

#[test]
fn switch_level_to_the_active_level_is_0_and_to_level_2_is_56() {
    // A2.5a step 1: target already active, 0 and no change; level 2 before G6, 56.
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    s.take_effects();
    assert_eq!(authed(&mut w, &mut s, HOST, 10, Command::SwitchLevel, &[1], 1000).0, Status::Ok);
    assert!(s.take_effects().is_empty(), "no change");
    assert_eq!(authed(&mut w, &mut s, HOST, 20, Command::SwitchLevel, &[2], 2000).0, Status::NotSupported);
    assert!(s.take_effects().is_empty());
}

#[test]
fn clear_calibration_refusals_in_order_then_cleared_and_logged_t_a1_63() {
    // A1.12 item 1 and Table A1-2: 58 during an update, 57 in a P2 session, 50 while armed.
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    w.up.began = true;
    w.p2 = true;
    w.armed = true;
    s.take_effects();
    assert_eq!(authed(&mut w, &mut s, HOST, 10, Command::ClearCalibration, &[], 1000).0, Status::UpdateInProgress);
    w.up.began = false;
    assert_eq!(authed(&mut w, &mut s, HOST, 20, Command::ClearCalibration, &[], 2000).0, Status::P2SessionRuns);
    w.p2 = false;
    assert_eq!(authed(&mut w, &mut s, HOST, 30, Command::ClearCalibration, &[], 3000).0, Status::Armed);
    w.armed = false;
    assert!(s.take_effects().is_empty(), "nothing cleared while refused");
    assert_eq!(authed(&mut w, &mut s, HOST, 40, Command::ClearCalibration, &[], 4000).0, Status::Ok);
    assert_eq!(s.take_effects().as_slice(), &[Effect::ClearCalibration]);
    assert!(log_texts(&mut w, &mut s, 4100).iter().any(|t| t == "calibration cleared by 192.168.1.5:50000"));
    // SET_CALIBRATION has the same 58 first.
    w.up.began = true;
    assert_eq!(authed(&mut w, &mut s, HOST, 50, Command::SetCalibration, &[0, 0, 0, 1, 0], 5000).0, Status::UpdateInProgress);
}

#[test]
fn set_config_refusals_of_the_whole_result_a1_6_c_4() {
    use g7250_proto::mgmt::payload::Config;
    let enc = |c: &Config| {
        let mut b = [0u8; 256];
        let n = c.encode(&mut b).unwrap();
        b[..n].to_vec()
    };
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    w.config = enc(&Config::factory());
    let mut id = 10;
    let mut now = 0;
    let mut try_cfg = |w: &mut World, s: &mut Server, c: Config| {
        id += 10;
        now += 1000;
        let st = authed(w, s, HOST, id, Command::SetConfig, &enc(&c), now).0;
        s.take_effects();
        st
    };
    // Maximum continuous TX time 0: invalid (48), not "tighter".
    assert_eq!(try_cfg(&mut w, &mut s, Config { max_tx_time_ms: Some(0), ..Default::default() }), Status::InvalidConfig);
    // A static address that is no host address of its netmask, and a gateway outside the subnet.
    let st = |a, g| Config { address_mode: Some(1), address: Some(a), netmask: Some([255, 255, 255, 0]), gateway: Some(g), ..Default::default() };
    assert_eq!(try_cfg(&mut w, &mut s, st([192, 168, 1, 255], [0; 4])), Status::InvalidConfig, "broadcast address");
    assert_eq!(try_cfg(&mut w, &mut s, st([192, 168, 1, 0], [0; 4])), Status::InvalidConfig, "network address");
    assert_eq!(try_cfg(&mut w, &mut s, st([192, 168, 1, 50], [192, 168, 2, 1])), Status::InvalidConfig, "gateway outside");
    // Gateway 0.0.0.0 means none and is allowed.
    assert_eq!(try_cfg(&mut w, &mut s, st([192, 168, 1, 50], [0; 4])), Status::Ok);
    // C-7 allow-list: a prefix longer than 32 is invalid; a valid list is stored and answered.
    let mut allow = [([0u8; 4], 0u8); g7250_proto::mgmt::payload::MAX_ALLOW];
    allow[0] = ([10, 0, 0, 0], 33);
    assert_eq!(try_cfg(&mut w, &mut s, Config { allow_count: Some(1), allow, ..Default::default() }), Status::InvalidConfig);
    allow[0] = ([10, 0, 0, 0], 8);
    id += 10;
    now += 1000;
    let (st_, p) = authed(&mut w, &mut s, HOST, id, Command::SetConfig, &enc(&Config { allow_count: Some(1), allow, ..Default::default() }), now);
    assert_eq!(st_, Status::Ok);
    let back = Config::decode(&p).unwrap();
    assert_eq!((back.allow_count, back.allow[0]), (Some(1), ([10, 0, 0, 0], 8)));
}

#[test]
fn a_region_change_in_a_p2_session_is_57_before_the_other_codes_t_a1_17_t_a1_65() {
    // T-A1-17: 57 in a P2 session, not armed. T-A1-65: a region other than 0 outside a session: 48.
    use g7250_proto::mgmt::payload::Config;
    let enc = |c: &Config| {
        let mut b = [0u8; 256];
        let n = c.encode(&mut b).unwrap();
        b[..n].to_vec()
    };
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    w.config = enc(&Config::factory());
    w.p2 = true;
    // Region 1 is also invalid (48), but the session's 57 comes first (A1.6 C-6).
    let c = Config { region: Some(1), ..Default::default() };
    assert_eq!(authed(&mut w, &mut s, HOST, 10, Command::SetConfig, &enc(&c), 1000).0, Status::P2SessionRuns);
    // The region in force, written again, is no change: accepted in a session.
    let c = Config { region: Some(0), ..Default::default() };
    assert_eq!(authed(&mut w, &mut s, HOST, 20, Command::SetConfig, &enc(&c), 2000).0, Status::Ok);
    // Outside the session region 1 is 48.
    w.p2 = false;
    let c = Config { region: Some(1), ..Default::default() };
    assert_eq!(authed(&mut w, &mut s, HOST, 30, Command::SetConfig, &enc(&c), 3000).0, Status::InvalidConfig);
    // Armed without a P2 session (level 2): 50, before the value check (A1.6 C-6; T-A1-25), and
    // nothing is disarmed or stored.
    let _ = s.take_effects(); // the accepted write at 20
    w.armed = true;
    assert_eq!(authed(&mut w, &mut s, HOST, 40, Command::SetConfig, &enc(&c), 4000).0, Status::Armed);
    assert!(s.take_effects().is_empty(), "no disarm, no store write");
    // The region in force written again while armed is no region change, but since 0126 a
    // SET_CONFIG with no item that drops the arm gets 50 while armed all the same, and nothing
    // is disarmed or stored.
    let c = Config { region: Some(0), ..Default::default() };
    assert_eq!(authed(&mut w, &mut s, HOST, 50, Command::SetConfig, &enc(&c), 5000).0, Status::Armed);
    assert!(s.take_effects().is_empty(), "0126: no disarm, no store write");
}

#[test]
fn a_fifth_host_evicts_the_least_recently_used_challenge_a1_10() {
    // A1.10 "Challenge per host": one per host (IP and port), up to 4; a fifth evicts the least
    // recently used.
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    let hosts: Vec<([u8; 4], u16)> = (0..5).map(|i| ([192, 168, 1, 30 + i as u8], 40_000)).collect();
    let mut ch = Vec::new();
    for (i, h) in hosts.iter().enumerate() {
        let c = w.call(&mut s, *h, &req(10 + i as u32, Command::GetChallenge, &[]), 100 * i as u64).unwrap().2;
        ch.push(<[u8; 16]>::try_from(c).unwrap());
    }
    // Host 0 asked first and is gone; hosts 1-4 still hold theirs.
    let use_it = |w: &mut World, s: &mut Server, h: ([u8; 4], u16), c: &[u8; 16], id: u32, now: u64| {
        let mut b = [0u8; 1000];
        let n = mgmt::build_request(&mut b, id, Command::ClearLog, &[], Some((&[7u8; 32], c))).unwrap();
        w.call(s, h, &b[..n], now).unwrap().1
    };
    assert_eq!(use_it(&mut w, &mut s, hosts[0], &ch[0], 100, 1_000), Status::AuthFailed, "evicted");
    // Hosts 1-4: accepted (the first opens the write session; the others wait for it, 35, which
    // is past the HMAC check, so their challenges were still there).
    assert_eq!(use_it(&mut w, &mut s, hosts[1], &ch[1], 110, 1_100), Status::Ok);
    for (k, i) in (2..5).enumerate() {
        assert_eq!(use_it(&mut w, &mut s, hosts[i], &ch[i], 120 + k as u32, 1_200), Status::Busy, "host {i}");
    }

    // Least recently used, not first asked: hosts 0-3 ask at 0, 100, 200, 300 ms; host 0 asks
    // again at 400; a fifth host at 500 evicts host 1, the oldest now, not host 0.
    let mut s = Server::new();
    let mut c = Vec::new();
    for (i, h) in hosts.iter().take(4).enumerate() {
        c.push(<[u8; 16]>::try_from(w.call(&mut s, *h, &req(200 + i as u32, Command::GetChallenge, &[]), 100 * i as u64).unwrap().2).unwrap());
    }
    c[0] = <[u8; 16]>::try_from(w.call(&mut s, hosts[0], &req(210, Command::GetChallenge, &[]), 400).unwrap().2).unwrap();
    w.call(&mut s, hosts[4], &req(211, Command::GetChallenge, &[]), 500).unwrap();
    assert_eq!(use_it(&mut w, &mut s, hosts[1], &c[1], 220, 1_000), Status::AuthFailed, "host 1 evicted");
    assert_eq!(use_it(&mut w, &mut s, hosts[0], &c[0], 221, 1_100), Status::Ok, "host 0 kept");
    assert_eq!(use_it(&mut w, &mut s, hosts[2], &c[2], 222, 1_200), Status::Busy, "host 2 kept (past the HMAC check)");
}

#[test]
fn a_datagram_that_is_no_request_is_dropped_silently_and_counted() {
    // A1.4: no magic, or a reply instead of a request: no answer at all.
    let mut s = Server::new();
    let mut w = World::new();
    let before = s.stats.drop_port[6];
    assert!(w.call(&mut s, HOST, b"XXXXXXXXXXXXXXXXXX", 0).is_none(), "no magic");
    let mut r = req(1, Command::Identify, &[]);
    assert!(w.call(&mut s, HOST, &r[..11], 10).is_none(), "under 12 bytes");
    r[6] = 2; // not a request
    assert!(w.call(&mut s, HOST, &r, 20).is_none(), "a reply type");
    assert_eq!(s.stats.drop_port[6] - before, 3, "each counted on the management port");
    assert_eq!(s.stats.mgmt_dropped_not_request, 1);
}

#[test]
fn stale_high_priority_packets_count_in_drop_1027_and_each_resync_is_reported_b11_6a() {
    let mut s = Server::new();
    // drop_1027 may hold other discards of port 1027 already; the stale ones add to it.
    s.stats.drop_port[3] = 2;
    assert_eq!(s.stats.set_hp_order(3, 0, 1), 0);
    assert_eq!((s.stats.hp_stale, s.stats.hp_release, s.stats.drop_port[3]), (3, 1, 5));
    // Two resyncs since the last copy: two log entries; the stale count goes on, not twice.
    assert_eq!(s.stats.set_hp_order(7, 2, 1), 2);
    assert_eq!((s.stats.hp_stale, s.stats.hp_resync, s.stats.drop_port[3]), (7, 2, 9));
    assert_eq!(s.stats.set_hp_order(7, 2, 1), 0, "nothing new");
    assert_eq!(s.stats.drop_port[3], 9);
    // GET_STATS names them as Table M-6 does.
    let t = s.stats.table_m6();
    let get = |n: &[u8]| t.iter().find(|(k, _)| *k == n).map(|(_, v)| *v);
    assert_eq!((get(b"hp_stale"), get(b"hp_resync"), get(b"hp_release"), get(b"drop_1027")), (Some(7), Some(2), Some(1), Some(9)));
}

// From fw/v2-m1 (fe3bd06), merged; its log helper is log_texts_at (the request id given).

fn log_texts_at(w: &mut World, s: &mut Server, id: u32, now: u64) -> Vec<String> {
    let log = w.call(s, HOST, &req(id, Command::ReadLog, &[0, 0, 0, 0]), now).unwrap().2;
    mgmt::payload::log_entries(&log).map(|e| String::from_utf8(e.unwrap().text.to_vec()).unwrap()).collect()
}

#[test]
fn clear_calibration_ends_the_set_and_its_p_rx_2_in_the_table_a1_3_order() {
    // The way back from a P-RX-2 candidate or set (A1.12; 0060): CLEAR_CALIBRATION. Refused
    // in the Table A1-3 order 58, 57, 50; then the effect and a log line with the source.
    use g7250_radio::mgmt::Effect;
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    w.up.began = true;
    w.p2 = true;
    w.armed = true;
    assert_eq!(authed(&mut w, &mut s, HOST, 10, Command::ClearCalibration, &[], 0).0, Status::UpdateInProgress);
    assert_eq!(authed(&mut w, &mut s, HOST, 20, Command::SetCalibration, &[0, 0, 0, 1, 0], 100).0, Status::UpdateInProgress);
    w.up.began = false;
    assert_eq!(authed(&mut w, &mut s, HOST, 30, Command::ClearCalibration, &[], 200).0, Status::P2SessionRuns);
    w.p2 = false;
    assert_eq!(authed(&mut w, &mut s, HOST, 40, Command::ClearCalibration, &[], 300).0, Status::Armed);
    assert!(s.take_effects().is_empty(), "nothing cleared while refused");
    w.armed = false;
    assert_eq!(authed(&mut w, &mut s, HOST, 50, Command::ClearCalibration, &[], 400).0, Status::Ok);
    assert_eq!(s.take_effects().as_slice(), &[Effect::ClearCalibration]);
    assert!(log_texts_at(&mut w, &mut s, 60, 500).iter().any(|t| t == "calibration cleared by 192.168.1.5:50000"));
}

#[test]
fn switch_level_1_is_taken_and_2_is_not_supported_yet() {
    // Level 1, the level in force: 0; level 2 only after G6 (0011): 56; any other value: 48.
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    assert_eq!(authed(&mut w, &mut s, HOST, 10, Command::SwitchLevel, &[1], 0).0, Status::Ok);
    assert_eq!(authed(&mut w, &mut s, HOST, 20, Command::SwitchLevel, &[2], 100).0, Status::NotSupported);
    assert_eq!(authed(&mut w, &mut s, HOST, 30, Command::SwitchLevel, &[0], 200).0, Status::InvalidConfig);
    assert_eq!(authed(&mut w, &mut s, HOST, 40, Command::SwitchLevel, &[3], 300).0, Status::InvalidConfig);
}

#[test]
fn a_static_address_must_be_a_host_with_its_gateway_in_the_subnet() {
    // SET_CONFIG with address mode 1 (A1.6 C-1, C-4; B3.9): the address must be a host of its
    // netmask, and a gateway other than 0.0.0.0 inside that subnet; otherwise 48 and nothing
    // stored.
    use g7250_proto::mgmt::payload::Config;
    use g7250_radio::mgmt::Effect;
    let enc = |c: &Config| {
        let mut b = [0u8; 256];
        let n = c.encode(&mut b).unwrap();
        b[..n].to_vec()
    };
    let st = |a: [u8; 4], g: Option<[u8; 4]>| Config { address_mode: Some(1), address: Some(a), netmask: Some([255, 255, 255, 0]), gateway: g, ..Default::default() };
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    let mut id = 10;
    for (c, want) in [
        (st([192, 168, 1, 0], None), Status::InvalidConfig),   // the network address
        (st([192, 168, 1, 255], None), Status::InvalidConfig), // the broadcast address
        (st([192, 168, 1, 20], Some([10, 0, 0, 1])), Status::InvalidConfig),
        (st([192, 168, 1, 20], Some([192, 168, 2, 1])), Status::InvalidConfig),
        (st([192, 168, 1, 20], Some([0, 0, 0, 0])), Status::Ok), // no gateway
        (st([192, 168, 1, 21], None), Status::Ok),               // the gateway item left out
        (st([192, 168, 1, 20], Some([192, 168, 1, 1])), Status::Ok),
    ] {
        let (got, _) = authed(&mut w, &mut s, HOST, id, Command::SetConfig, &enc(&c), id as u64 * 100);
        assert_eq!(got, want, "{c:?}");
        let fx = s.take_effects();
        assert_eq!(fx.iter().any(|e| matches!(e, Effect::SetConfig(..))), want == Status::Ok, "{c:?}: {fx:?}");
        id += 10;
    }
}

#[test]
fn a_datagram_on_7251_that_is_no_request_is_dropped_and_counted() {
    // B11.1: discarded datagrams per receiving port; 7251 is drop_port[6] (drop_7251).
    let mut s = Server::new();
    let mut w = World::new();
    let good = req(1, Command::Identify, &[]);
    for (i, d) in [vec![0u8; 20], good[..3].to_vec(), good[..8].to_vec(), good[..11].to_vec()].into_iter().enumerate() {
        let before = s.stats.drop_port[6];
        assert!(w.call(&mut s, HOST, &d, 100 * i as u64).is_none(), "case {i}: no reply");
        assert_eq!(s.stats.drop_port[6], before + 1, "case {i}");
    }
    // A whole request is not counted there.
    let before = s.stats.drop_port[6];
    assert!(w.call(&mut s, HOST, &good, 1000).is_some());
    assert_eq!(s.stats.drop_port[6], before);
}

#[test]
fn update_payload_checks_verify_abort_rollback_and_the_activate_flags() {
    // A1.8; Table M-1; 0056: UPDATE_VERIFY, UPDATE_ABORT and ROLLBACK take no payload, so one is
    // a malformed request (17, before authentication); UPDATE_ACTIVATE takes one flag byte: any
    // other size is 17, the foreign flag (and any other value but 0) 56 (A1.8a item 3).
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    for (i, c) in [Command::UpdateVerify, Command::UpdateAbort, Command::Rollback].into_iter().enumerate() {
        let id = 10 + 10 * i as u32;
        assert_eq!(authed(&mut w, &mut s, HOST, id, c, &[0], 100 * i as u64).0, Status::Malformed, "{c:?} with a payload");
    }
    assert_eq!(authed(&mut w, &mut s, HOST, 50, Command::UpdateActivate, &[], 500).0, Status::Malformed);
    assert_eq!(authed(&mut w, &mut s, HOST, 60, Command::UpdateActivate, &[0, 0], 600).0, Status::Malformed);
    s.take_effects();
    assert_eq!(authed(&mut w, &mut s, HOST, 70, Command::UpdateActivate, &[1], 700).0, Status::NotSupported, "a foreign image");
    assert_eq!(authed(&mut w, &mut s, HOST, 80, Command::UpdateActivate, &[2], 800).0, Status::NotSupported);
    assert!(s.take_effects().is_empty(), "nothing activated");
}

#[test]
fn a_failing_rng_gives_no_challenge_and_nothing_is_kept() {
    // GET_CHALLENGE needs a random challenge (A1.10); without one it is refused (56) rather than
    // answered with a guessable value, and no challenge is held for the host.
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    w.rng_fails = true;
    let (_, st, p) = w.call(&mut s, HOST, &req(10, Command::GetChallenge, &[]), 0).unwrap();
    assert_eq!((st, p.len()), (Status::NotSupported, 0));
    // A write signed with any challenge then fails (33): none is held.
    let mut b = [0u8; 1000];
    let n = mgmt::build_request(&mut b, 11, Command::ClearLog, &[], Some((&[7; 32], &[0u8; 16]))).unwrap();
    assert_eq!(w.call(&mut s, HOST, &b[..n], 1).unwrap().1, Status::AuthFailed);
    // The RNG back: challenges again.
    w.rng_fails = false;
    assert_eq!(w.call(&mut s, HOST, &req(12, Command::GetChallenge, &[]), 2).unwrap().1, Status::Ok);
}

static LONG_MODEL: [u8; 255] = [b'G'; 255];
static LONG_SERIAL: [u8; 255] = [b'S'; 255];
static TOO_LONG: [u8; 256] = [b'G'; 256];

#[test]
fn identify_fits_a_reply_at_its_largest_and_a_text_no_tlv_holds_is_too_large() {
    // IDENTIFY (Table M-2) is TLVs of at most 255 bytes each: with the model and serial at 255
    // bytes the reply still fits the 1400 bytes of A1.4 and is answered 0. A text longer than a
    // TLV can carry cannot be encoded: 19, never a cut reply. (No such text occurs in this
    // firmware; the answer is the guard.)
    let mut s = Server::new();
    let mut w = World::new();
    w.id.model = &LONG_MODEL;
    w.id.serial = Some(&LONG_SERIAL);
    let (_, st, p) = w.call(&mut s, HOST, &req(10, Command::Identify, &[]), 0).unwrap();
    assert_eq!(st, Status::Ok);
    let back = Identify::decode(&p).unwrap();
    assert_eq!((back.model.len(), back.serial.map(|x| x.len())), (255, Some(255)));
    w.id.model = &TOO_LONG;
    let (_, st, p) = w.call(&mut s, HOST, &req(20, Command::Identify, &[]), 10).unwrap();
    assert_eq!((st, p.len()), (Status::TooLarge, 0));
}

#[test]
fn set_calibration_checks_the_0095_encodings_of_p_sen_1_and_p_pwr_2() {
    // 0095: a P-SEN-1 or P-PWR-2 value whose length or rules do not hold gets 48 and
    // nothing is stored; a valid one is taken.
    let cal = |id: &[u8], v: &[u8]| {
        let mut p = vec![0, 0, 0, 1, 0];
        p.push(id.len() as u8);
        p.extend_from_slice(id);
        p.extend_from_slice(&(v.len() as u16).to_be_bytes());
        p.extend_from_slice(v);
        p
    };
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    s.take_effects();
    assert_eq!(authed(&mut w, &mut s, HOST, 10, Command::SetCalibration, &cal(b"P-SEN-1", &[1]), 100).0, Status::InvalidConfig);
    assert_eq!(authed(&mut w, &mut s, HOST, 20, Command::SetCalibration, &cal(b"P-PWR-2", &[0; 59]), 200).0, Status::InvalidConfig);
    assert!(s.take_effects().is_empty(), "nothing stored");
    // Under 0094 (b) P-PWR-2 is a board value, built in (calset::values::BUILD_P_PWR_2): a good one
    // in a set gets 48 too.
    let good: Vec<u8> = [2000u32, 3000, 1_000, 60_000, 70_000, 80_000, 90_000, 5_000, 10_500, 11_730, 15_870, 20_000, 30_000, 25_000, 0].iter().flat_map(|x| x.to_be_bytes()).collect();
    assert!(g7250_radio::calset::PPwr2::decode(&good).is_ok(), "the value itself decodes");
    assert_eq!(authed(&mut w, &mut s, HOST, 25, Command::SetCalibration, &cal(b"P-PWR-2", &good), 250).0, Status::InvalidConfig);
    assert!(s.take_effects().is_empty());
    let mut v = vec![0u8, 1, 0b0011, 0x0F, 0xFF, 0, 0, 0, 0, 1];
    for c in [1u32, 1, 1, 1, 0, 0] {
        v.extend_from_slice(&c.to_be_bytes());
    }
    assert_eq!(authed(&mut w, &mut s, HOST, 30, Command::SetCalibration, &cal(b"P-SEN-1", &v), 300).0, Status::Ok);
}

#[test]
fn get_sensors_raw_needs_no_auth_works_without_a_session_and_changes_nothing_0098() {
    use g7250_proto::mgmt::payload::{decode_sensors_raw, encode_sensors_raw, sensor_kind, SensorRaw};
    let mut s = Server::new();
    let mut w = World::new();
    let e = [
        SensorRaw { kind: sensor_kind::FWD_POWER, index: 0, raw: 100, read_ms: 990 },
        SensorRaw { kind: sensor_kind::PA_TEMP, index: 0, raw: 2000, read_ms: 990 },
    ];
    let mut b = [0u8; 64];
    let n = encode_sensors_raw(1000, &e, &mut b).unwrap();
    w.sensors_raw = b[..n].to_vec();
    s.take_effects();
    let (id, st, p) = w.call(&mut s, HOST, &req(10, Command::GetSensorsRaw, &[]), 1000).unwrap();
    assert_eq!((id, st), (10, Status::Ok), "no secret, no session, no authentication");
    let (up, it) = decode_sensors_raw(&p).unwrap();
    assert_eq!((up, it.collect::<Vec<_>>()), (1000, e.to_vec()));
    assert!(s.take_effects().is_empty(), "reading changes nothing");
    // No reading yet: an empty payload from the board stands for "nothing to list"; the reply
    // is what the board gave.
    w.sensors_raw = { let mut b = [0u8; 8]; let n = encode_sensors_raw(5, &[], &mut b).unwrap(); b[..n].to_vec() };
    let p = w.call(&mut s, HOST, &req(20, Command::GetSensorsRaw, &[]), 1100).unwrap().2;
    assert_eq!(p, [0, 0, 0, 5, 0]);
    // The decoder refuses a cut reply.
    assert!(decode_sensors_raw(&[0, 0, 0, 5, 1, 0]).is_err());
    // A request with a payload is malformed: 17 (A1.4 "Malformed payload"; 0056).
    assert_eq!(w.call(&mut s, HOST, &req(30, Command::GetSensorsRaw, &[0]), 1200).unwrap().1, Status::Malformed);
}

#[test]
fn a_set_holding_only_p_pwr_5_is_stored_and_a_bad_length_gets_48_0112() {
    // 0112 point 3: the operator sets the bias step by step with a set holding P-PWR-5 (an
    // incomplete set, A1.12); its value per Table P-1 (formerly P-4) (0106), any other length 48.
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    let entry = |v: &[u8]| {
        let mut e = vec![0, 0, 0, 1, 0, 7];
        e.extend_from_slice(b"P-PWR-5");
        e.extend_from_slice(&(v.len() as u16).to_be_bytes());
        e.extend_from_slice(v);
        e
    };
    assert_eq!(authed(&mut w, &mut s, HOST, 10, Command::SetCalibration, &entry(&[0, 1, 0, 2, 0]), 0).0, Status::InvalidConfig);
    assert!(s.take_effects().is_empty(), "nothing stored");
    let good = entry(&[0, 100, 0, 200, 1, 44]);
    let (st, _) = authed(&mut w, &mut s, HOST, 20, Command::SetCalibration, &good, 10);
    assert_eq!(st, Status::Ok);
    match &s.take_effects()[0] {
        Effect::SetCalibration(v) => assert_eq!(g7250_radio::calset::p_pwr_5_of_set(v), Some([100, 200, 300])),
        e => panic!("{e:?}"),
    }
}

#[test]
#[cfg(not(feature = "measurement"))]
fn set_measurement_flag_in_a_release_is_an_unknown_command_0105() {
    // 0105: only a measurement build knows 0x0070. A release (no feature `measurement`) holds
    // neither its handler nor its state, and answers 16 whatever the payload: the 5-byte form of
    // a measurement build, any other length, signed or not, in a P2 session or armed. The reply
    // holds nothing, nothing is logged about it, and no effect reaches the board.
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    s.take_effects();
    let five = [0, 0, 0x13, 0x88, 25];
    let mut id = 0;
    let mut t = 0;
    for (p2, armed) in [(false, false), (true, false), (false, true)] {
        w.p2 = p2;
        w.armed = armed;
        for payload in [&five[..], &[0, 0, 0, 0, 0][..], &5000u32.to_be_bytes()[..], &[][..], &[1][..], &[0; 6][..]] {
            id += 10;
            t += 250;
            let (st, reply) = authed(&mut w, &mut s, HOST, id, Command::SetMeasurementFlag, payload, t);
            assert_eq!((st, reply.len()), (Status::UnknownCommand, 0), "signed, {payload:?}, p2 {p2} armed {armed}");
            id += 10;
            let (_, st, reply) = w.call(&mut s, HOST, &req(id, Command::SetMeasurementFlag, payload), t).unwrap();
            assert_eq!((st, reply.len()), (Status::UnknownCommand, 0), "unsigned, {payload:?}");
        }
    }
    // 0125, 0127: RF_PATH_TEST (0x0071) likewise, its 2-byte and 5-byte forms and any other.
    for payload in [&[0x41, 1][..], &[0, 0][..], &[][..], &[1, 2, 3][..], &[0, 0, 1, 2, 3][..]] {
        id += 10;
        t += 250;
        let (st, reply) = authed(&mut w, &mut s, HOST, id, Command::RfPathTest, payload, t);
        assert_eq!((st, reply.len()), (Status::UnknownCommand, 0), "RF_PATH_TEST signed, {payload:?}");
    }
    assert!(s.take_effects().is_empty());
    let log: Vec<String> = log_texts(&mut w, &mut s, 60_000);
    assert!(!log.iter().any(|l| l.contains("measurement") || l.contains("rf-path test")), "nothing logged about it: {log:?}");
}

#[test]
#[cfg(feature = "measurement")]
fn set_measurement_flag_in_a_measurement_build_follows_0105() {
    use g7250_radio::mgmt::Effect;
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    s.take_effects();
    // The request (0105 as amended, spec/draft a321d95): the power cap (u32, mW PEP), then the
    // drive cap (u8); the reply gives both in force.
    let cap = |v: u32, d: u8| [&v.to_be_bytes()[..], &[d]].concat();
    let mut t = 0u64;
    let mut id = 0u32;
    // 250 ms apart: two replies per send stay under 20 per second per source (Table M-6).
    let mut send = |w: &mut World, s: &mut Server, p: &[u8]| {
        t += 250;
        id += 10;
        authed(w, s, HOST, id, Command::SetMeasurementFlag, p, t)
    };
    // Any length but 5: 17, before authentication; the old 4-byte form too.
    assert_eq!(w.call(&mut s, HOST, &req(1, Command::SetMeasurementFlag, &[0, 0, 5]), 0).unwrap().1, Status::Malformed);
    assert_eq!(w.call(&mut s, HOST, &req(3, Command::SetMeasurementFlag, &1000u32.to_be_bytes()), 0).unwrap().1, Status::Malformed);
    assert_eq!(w.call(&mut s, HOST, &req(5, Command::SetMeasurementFlag, &[0; 6]), 0).unwrap().1, Status::Malformed);
    // Unauthenticated: 32 (no trailer) as any authenticated command.
    assert_eq!(w.call(&mut s, HOST, &req(7, Command::SetMeasurementFlag, &cap(1000, 10)), 1).unwrap().1, Status::AuthRequired);
    // A first setting since the start above 5 W or above drive 25: 48, nothing changes.
    assert_eq!(send(&mut w, &mut s, &cap(5_001, 25)).0, Status::InvalidConfig);
    assert_eq!(send(&mut w, &mut s, &cap(5_000, 26)).0, Status::InvalidConfig);
    assert!(s.take_effects().is_empty());
    assert_eq!((s.measurement_cap(), s.measurement_drive_cap()), (0, 0));
    // 57 in a P2 session, 50 while armed or keyed.
    w.p2 = true;
    assert_eq!(send(&mut w, &mut s, &cap(5_000, 25)).0, Status::P2SessionRuns);
    w.p2 = false;
    w.armed = true;
    assert_eq!(send(&mut w, &mut s, &cap(5_000, 25)).0, Status::Armed);
    w.armed = false;
    // 5 W and drive 25: set; the reply is both caps in force.
    let (st, p) = send(&mut w, &mut s, &cap(5_000, 25));
    assert_eq!((st, p.as_slice()), (Status::Ok, &cap(5_000, 25)[..]));
    assert_eq!(s.take_effects().as_slice(), &[Effect::MeasurementFlag(5_000, 25)]);
    assert_eq!((s.measurement_cap(), s.measurement_drive_cap()), (5_000, 25));
    // Later settings may raise the power cap to the highest band maximum (100 W), never beyond,
    // and the drive cap to 255.
    assert_eq!(send(&mut w, &mut s, &cap(20_000, 255)).0, Status::Ok);
    assert_eq!(send(&mut w, &mut s, &cap(100_001, 255)).0, Status::InvalidConfig);
    assert_eq!((s.measurement_cap(), s.measurement_drive_cap()), (20_000, 255), "unchanged by the refusal");
    // At the highest band maximum itself: taken (boundary mutation, m4-plan H1).
    assert_eq!(send(&mut w, &mut s, &cap(100_000, 255)).0, Status::Ok);
    assert_eq!((s.measurement_cap(), s.measurement_drive_cap()), (100_000, 255));
    assert_eq!(send(&mut w, &mut s, &cap(20_000, 255)).0, Status::Ok);
    assert_eq!((s.measurement_cap(), s.measurement_drive_cap()), (20_000, 255));
    // 0 clears it, whatever the drive byte; the reply says 0, 0.
    let (st, p) = send(&mut w, &mut s, &cap(0, 99));
    assert_eq!((st, p.as_slice()), (Status::Ok, &cap(0, 0)[..]));
    assert_eq!((s.measurement_cap(), s.measurement_drive_cap()), (0, 0));
    // The log lines (a measurement build's image only, like the whole handler).
    let log: Vec<String> = log_texts(&mut w, &mut s, 20_000);
    assert!(log.iter().any(|l| l == "measurement flag set: cap 5000 mW, drive cap 25 by 192.168.1.5:50000"));
    assert!(log.iter().any(|l| l == "measurement flag cleared by 192.168.1.5:50000"));
    // A session end or fault: the board clears the server's copy, both caps.
    assert_eq!(send(&mut w, &mut s, &cap(5_000, 25)).0, Status::Ok);
    s.clear_measurement();
    assert_eq!((s.measurement_cap(), s.measurement_drive_cap()), (0, 0));
    // fw-m2's review of f906676: each accepted command is marked once for the board's sync
    // (flag_sync applies it, not a drop earlier in the pass); a refused one is not, nor is the
    // board's clear.
    s.take_measurement_command();
    assert!(!s.take_measurement_command());
    assert_eq!(send(&mut w, &mut s, &cap(5_000, 25)).0, Status::Ok);
    assert!(s.take_measurement_command());
    assert!(!s.take_measurement_command(), "once");
    assert_eq!(send(&mut w, &mut s, &cap(0, 0)).0, Status::Ok);
    assert!(s.take_measurement_command(), "a clear by command too");
    w.p2 = true;
    assert_eq!(send(&mut w, &mut s, &cap(5_000, 25)).0, Status::P2SessionRuns);
    w.p2 = false;
    assert_eq!(send(&mut w, &mut s, &cap(100_001, 25)).0, Status::InvalidConfig);
    s.clear_measurement();
    assert!(!s.take_measurement_command(), "refusals and the board's clear are no command");
}

#[test]
#[cfg(feature = "measurement")]
fn the_drive_under_the_flag_is_the_lowest_of_byte_345_reduce_and_the_drive_cap_0105() {
    // 0105 as amended (a321d95): the drive in force is the lowest of the host's byte 345, the drive
    // REDUCE leaves and the drive cap; with P-PWR-1 in the set the drive cap no longer applies.
    use g7250_radio::mgmt::write::measurement_drive;
    for host in [0u8, 10, 25, 200, 255] {
        for reduced in [0u8, 20, 255] {
            for drive_cap in [0u8, 25, 255] {
                assert_eq!(measurement_drive(host, reduced, drive_cap, false), host.min(reduced).min(drive_cap));
                assert_eq!(measurement_drive(host, reduced, drive_cap, true), host.min(reduced));
            }
        }
    }
}

#[test]
#[cfg(feature = "measurement")]
fn a_test_state_ends_once_a_session_runs_or_a_fault_holds_before_any_register_packet_m4_step_3() {
    // 0125 (a): a test state ends at a session start or a fault entry. M4 step 3 note: at the
    // session's start, before any arm write. An arm comes only in a register packet (7250), so the
    // board asks rf_path_end_if before each one and at every pass (net.rs; the layout guard).
    #[derive(Default)]
    struct Out(Vec<Option<u8>>);
    impl g7250_radio::rf_path_test::Outputs for Out {
        fn set(&mut self, frame: u8, _tx: bool, _latches: Option<[u8; 3]>) -> u64 {
            self.0.push(Some(frame));
            1
        }
        fn safe(&mut self) -> u64 {
            self.0.push(None);
            2
        }
    }
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    w.rf_on = true;
    let mut o = Out::default();
    assert!(!s.rf_path_end_if(true, true, &mut o), "no test state: nothing to end");
    assert!(o.0.is_empty(), "nothing driven");
    for (session, fault) in [(true, false), (false, true), (true, true)] {
        let t = 1000 + 1000 * w.rf_log.len() as u64;
        assert_eq!(authed(&mut w, &mut s, HOST, 10 + t as u32, Command::RfPathTest, &[0x41, 0], t).0, Status::Ok);
        assert!(s.rf_path_active());
        assert!(!s.rf_path_end_if(false, false, &mut o), "neither: it stands");
        assert!(s.rf_path_active() && o.0.is_empty());
        assert!(s.rf_path_end_if(session, fault, &mut o), "{session} {fault}");
        assert_eq!(o.0, [None], "the outputs to the safe state");
        assert!(!s.rf_path_active());
        assert!(!s.rf_path_end_if(session, fault, &mut o), "once");
        o.0.clear();
    }
}

#[test]
#[cfg(feature = "measurement")]
fn the_measurement_cap_per_band_is_the_cap_under_each_band_s_maximum_and_the_cap_at_50_mhz_0105_0128() {
    use g7250_radio::mgmt::write::{highest_band_max_mw, measurement_band_cap};
    assert_eq!(highest_band_max_mw(), 100_000);
    assert_eq!(measurement_band_cap(5_000, 0), 5_000, "1.8 MHz: the cap");
    assert_eq!(measurement_band_cap(100_000, 4), 100_000);
    assert_eq!(measurement_band_cap(5_000, 9), 5_000, "50 MHz: the flag's cap (0128), not its 0 W maximum");
    assert_eq!(measurement_band_cap(5_000, 99), 0, "no such band");
}

/// ctl's example reply (g7250ctl src/sensors.rs at ctl/main 3318fac, `example()`), byte for byte:
/// uptime 123 456 ms, five entries read at 123 450 ms.
const CTL_SENSORS_RAW_EXAMPLE: [u8; 45] = [
    0x00, 0x01, 0xE2, 0x40, 0x05, //
    0, 0, 0x01, 0x23, 0x00, 0x01, 0xE2, 0x3A, //
    1, 0, 0x00, 0x45, 0x00, 0x01, 0xE2, 0x3A, //
    2, 0, 0x0A, 0xBC, 0x00, 0x01, 0xE2, 0x3A, //
    3, 0, 0x0D, 0xEF, 0x00, 0x01, 0xE2, 0x3A, //
    5, 0, 0x07, 0x89, 0x00, 0x01, 0xE2, 0x3A,
];

#[test]
fn get_sensors_raw_agrees_with_g7250ctl_byte_for_byte_0098() {
    // 0098 (accepted): the firmware's encoding, its decoding and the server's reply against the
    // bytes ctl decodes (ctl/main 3318fac), so tool and firmware read the same words.
    use g7250_proto::mgmt::payload::{decode_sensors_raw, encode_sensors_raw, sensor_kind, SensorRaw};
    let entries = [(sensor_kind::FWD_POWER, 0x0123u16), (sensor_kind::REV_POWER, 0x0045), (sensor_kind::PA_TEMP, 0x0ABC), (sensor_kind::SUPPLY_V, 0x0DEF), (sensor_kind::PA_CURRENT, 0x0789)]
        .map(|(kind, raw)| SensorRaw { kind, index: 0, raw, read_ms: 123_450 });
    // The firmware encodes exactly ctl's bytes.
    let mut b = [0u8; 64];
    let n = encode_sensors_raw(123_456, &entries, &mut b).unwrap();
    assert_eq!(&b[..n], &CTL_SENSORS_RAW_EXAMPLE[..]);
    // And reads them back as ctl does (its the_notes_example_decodes).
    let (up, it) = decode_sensors_raw(&CTL_SENSORS_RAW_EXAMPLE).unwrap();
    let got: Vec<SensorRaw> = it.collect();
    assert_eq!((up, got.len()), (123_456, 5));
    assert_eq!(got[2], SensorRaw { kind: 2, index: 0, raw: 0x0ABC, read_ms: 123_450 });
    assert_eq!(got[4].kind, 5);
    // ctl's length rules (the_length_must_be_5_plus_8n): 5 + 8 n exactly, at least 5.
    assert_eq!(decode_sensors_raw(&[0, 0, 0, 1, 0]).map(|(u, it)| (u, it.count())), Ok((1, 0)), "no reading yet");
    let mut long = CTL_SENSORS_RAW_EXAMPLE.to_vec();
    long.push(0);
    assert!(decode_sensors_raw(&long).is_err());
    assert!(decode_sensors_raw(&CTL_SENSORS_RAW_EXAMPLE[..12]).is_err());
    assert!(decode_sensors_raw(&[0, 0, 0]).is_err());
    // The kinds in ctl's order (kind_name: forward power, reverse power, PA temperature, supply
    // voltage, supply current, PA current, exciter power).
    assert_eq!(
        [sensor_kind::FWD_POWER, sensor_kind::REV_POWER, sensor_kind::PA_TEMP, sensor_kind::SUPPLY_V, sensor_kind::SUPPLY_CURRENT, sensor_kind::PA_CURRENT, sensor_kind::EXCITER_POWER],
        [0, 1, 2, 3, 4, 5, 6]
    );
    // The command code ctl sends.
    assert_eq!(Command::GetSensorsRaw as u16, 0x0063);
    // The server answers the board's reply unchanged, with no secret and no session.
    let mut s = Server::new();
    let mut w = World::new();
    w.sensors_raw = CTL_SENSORS_RAW_EXAMPLE.to_vec();
    let (id, st, p) = w.call(&mut s, HOST, &req(7, Command::GetSensorsRaw, &[]), 0).unwrap();
    assert_eq!((id, st), (7, Status::Ok));
    assert_eq!(p.as_slice(), &CTL_SENSORS_RAW_EXAMPLE[..], "the reply ctl reads");
}

/// 0125 (a): RF_PATH_TEST, measurement builds only: the framing group (17), then 58, 57, 50, then
/// 48 while the flag is set or with a T/R state other than 0 or 1; the test state with its log
/// line and the uptime of the change; frame 0 with T/R 0 ends it; any request but RF_PATH_TEST
/// and the reads ends it; a build whose board cannot drive the outputs, and a release, answer 16.
#[cfg(feature = "measurement")]
#[test]
fn rf_path_test_statuses_test_state_and_its_ends_0125() {
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    s.network_up(0);
    // Without the board's outputs: unknown, as in a release.
    assert_eq!(authed(&mut w, &mut s, HOST, 10, Command::RfPathTest, &[0x41, 0], 1000).0, Status::UnknownCommand);
    w.rf_on = true;
    // A payload other than 2 bytes: 17, before authentication.
    assert_eq!(w.call(&mut s, HOST, &req(20, Command::RfPathTest, &[0x41]), 2000).unwrap().1, Status::Malformed);
    assert_eq!(w.call(&mut s, HOST, &req(21, Command::RfPathTest, &[0x41, 0, 0]), 2100).unwrap().1, Status::Malformed);
    // In the precedence of Table A1-3: 57 before 50.
    w.p2 = true;
    w.armed = true;
    assert_eq!(authed(&mut w, &mut s, HOST, 30, Command::RfPathTest, &[0x41, 0], 3000).0, Status::P2SessionRuns);
    w.p2 = false;
    assert_eq!(authed(&mut w, &mut s, HOST, 40, Command::RfPathTest, &[0x41, 0], 4000).0, Status::Armed);
    w.armed = false;
    assert_eq!(authed(&mut w, &mut s, HOST, 50, Command::RfPathTest, &[0x41, 2], 5000).0, Status::InvalidConfig, "T/R state 2");
    assert!(w.rf_log.is_empty(), "nothing driven by a refusal");
    // A test state: chain A 0x41, T/R at their transmit levels; the reply is the uptime of the change.
    let (st, r) = authed(&mut w, &mut s, HOST, 60, Command::RfPathTest, &[0x41, 1], 6000);
    assert_eq!((st, r.as_slice()), (Status::Ok, &(6_001_007u64).to_be_bytes()[..]));
    assert_eq!(w.rf_log, [Some((0x41, true))]);
    assert!(s.rf_path_active());
    // Reads leave it standing; GET_CHALLENGE too (the next RF_PATH_TEST needs one).
    w.call(&mut s, HOST, &req(70, Command::Identify, &[]), 7000).unwrap();
    w.call(&mut s, HOST, &req(71, Command::GetConfig, &[]), 7100).unwrap();
    assert!(s.rf_path_active() && w.rf_log.len() == 1);
    // While the flag would be set: 48. (The flag needs its own command, which ends the test state
    // first: any request but RF_PATH_TEST and the reads.)
    let (st, _) = authed(&mut w, &mut s, HOST, 80, Command::SetMeasurementFlag, &[0, 0, 0x13, 0x88, 10], 8000);
    assert_eq!(st, Status::Ok);
    assert_eq!(w.rf_log.last(), Some(&None), "SET_MEASUREMENT_FLAG ended the test state");
    assert!(!s.rf_path_active());
    assert_eq!(authed(&mut w, &mut s, HOST, 90, Command::RfPathTest, &[0x41, 0], 9000).0, Status::InvalidConfig, "flag set");
    assert_eq!(authed(&mut w, &mut s, HOST, 100, Command::SetMeasurementFlag, &[0, 0, 0, 0, 0], 10000).0, Status::Ok);
    // Frame 0 with T/R 0 ends it.
    authed(&mut w, &mut s, HOST, 110, Command::RfPathTest, &[0x02, 0], 11000);
    let n = w.rf_log.len();
    let (st, r) = authed(&mut w, &mut s, HOST, 120, Command::RfPathTest, &[0, 0], 12000);
    assert_eq!((st, r.as_slice()), (Status::Ok, &(12_001_009u64).to_be_bytes()[..]));
    assert_eq!(&w.rf_log[n..], [None]);
    assert!(!s.rf_path_active());
    // During a firmware update: 58, in Table A1-3's order before 57 and 50.
    w.up.began = true;
    w.p2 = true;
    assert_eq!(authed(&mut w, &mut s, HOST, 125, Command::RfPathTest, &[0x41, 0], 12500).0, Status::UpdateInProgress);
    w.up.began = false;
    w.p2 = false;
    // An unconfirmed trial boot is an update in progress too (A1.8 "No update during a trial
    // boot", 0043; spec 86336b5): 58, nothing driven (the board's in_progress: stager or trial).
    w.up.trial = true;
    assert_eq!(authed(&mut w, &mut s, HOST, 126, Command::RfPathTest, &[0x41, 0], 12600).0, Status::UpdateInProgress);
    assert_eq!(authed(&mut w, &mut s, HOST, 127, Command::RfPathTest, &[0, 0, 1, 2, 3], 12700).0, Status::UpdateInProgress);
    w.up.trial = false;
    assert_eq!(w.rf_log.len(), n + 1, "nothing driven by a refusal");
    assert!(w.rf_latches.is_empty());
    // Each test state is logged (A1.7) as "rf-path test: frame 0x<hh> tr <t> source <a>:<p>"
    // (spec c54361a); the spec names no line for its end.
    let log = w.call(&mut s, HOST, &req(130, Command::ReadLog, &[0, 0, 0, 0]), 13000).unwrap().2;
    let texts: Vec<_> = mgmt::payload::log_entries(&log).map(|e| String::from_utf8(e.unwrap().text.to_vec()).unwrap()).collect();
    let (a, b, c, d) = (HOST.0[0], HOST.0[1], HOST.0[2], HOST.0[3]);
    assert!(texts.contains(&format!("rf-path test: frame 0x41 tr 1 source {a}.{b}.{c}.{d}:{}", HOST.1)), "{texts:?}");
    assert!(texts.contains(&format!("rf-path test: frame 0x02 tr 0 source {a}.{b}.{c}.{d}:{}", HOST.1)), "{texts:?}");
    assert!(!texts.iter().any(|t| t.starts_with("rf-path test: frame 0x00")), "the end is no test state: {texts:?}");
    assert!(!texts.iter().any(|t| t.contains("latches")), "a 2-byte command writes no latch: {texts:?}");
    assert!(texts.iter().all(|t| t.len() <= g7250_safety::logring::TEXT), "every entry whole");
    assert!(w.rf_latches.is_empty() && !s.atu_latches_written());
}

/// Spec 6e087db and 311fc28: while a fault holds (SAFETY_STATE 1) every RF_PATH_TEST, 2 or 5
/// bytes, gets 48 and drives nothing, ordered with the flag's 48 after 57, 50 and 58; a test
/// state is logged at its start and at each change of frame, T/R state or latch values, not at
/// a renewal with the same bytes.
#[cfg(feature = "measurement")]
#[test]
fn rf_path_test_is_refused_during_a_fault_and_logged_only_at_a_start_or_a_change() {
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    w.rf_on = true;
    s.network_up(0);
    w.in_fault = true;
    for (id, p) in [(10, &[0x41, 0][..]), (11, &[0, 0, 1, 2, 3][..]), (12, &[0, 0][..])] {
        assert_eq!(authed(&mut w, &mut s, HOST, id, Command::RfPathTest, p, 1000 + 10 * id as u64).0, Status::InvalidConfig, "{p:?} in a fault");
    }
    assert!(w.rf_log.is_empty() && w.rf_latches.is_empty() && !s.atu_latches_written() && !s.rf_path_active(), "nothing driven");
    // 57, 50 and 58 come first.
    w.p2 = true;
    assert_eq!(authed(&mut w, &mut s, HOST, 20, Command::RfPathTest, &[0x41, 0], 2000).0, Status::P2SessionRuns);
    w.p2 = false;
    w.armed = true;
    assert_eq!(authed(&mut w, &mut s, HOST, 21, Command::RfPathTest, &[0x41, 0], 2100).0, Status::Armed);
    w.armed = false;
    w.up.began = true;
    assert_eq!(authed(&mut w, &mut s, HOST, 22, Command::RfPathTest, &[0x41, 0], 2200).0, Status::UpdateInProgress);
    w.up.began = false;
    w.in_fault = false;
    // A start logs; renewals with the same bytes do not; a change does; after an end the same
    // bytes are a start again.
    let n0 = log_texts(&mut w, &mut s, 2500).iter().filter(|t| t.starts_with("rf-path test")).count();
    for (id, t) in [(30, 3000), (31, 3500), (32, 4000)] {
        assert_eq!(authed(&mut w, &mut s, HOST, id, Command::RfPathTest, &[0x41, 0], t).0, Status::Ok);
    }
    authed(&mut w, &mut s, HOST, 33, Command::RfPathTest, &[0x41, 1], 4500);
    authed(&mut w, &mut s, HOST, 34, Command::RfPathTest, &[0x41, 1], 5000);
    for (id, t) in [(35, 5500), (36, 6000)] {
        authed(&mut w, &mut s, HOST, id, Command::RfPathTest, &[0, 0, 1, 2, 3], t);
    }
    authed(&mut w, &mut s, HOST, 37, Command::RfPathTest, &[0, 0, 1, 2, 4], 6500);
    authed(&mut w, &mut s, HOST, 38, Command::RfPathTest, &[0, 0], 7000);
    authed(&mut w, &mut s, HOST, 39, Command::RfPathTest, &[0, 0, 1, 2, 4], 7500);
    assert_eq!(w.rf_log.iter().filter(|e| e.is_some()).count(), 9, "every renewal drives again");
    let texts: Vec<String> = log_texts(&mut w, &mut s, 8000).into_iter().filter(|t| t.starts_with("rf-path test")).skip(n0).collect();
    let src = format!("{}.{}.{}.{}:{}", HOST.0[0], HOST.0[1], HOST.0[2], HOST.0[3], HOST.1);
    assert_eq!(
        texts,
        [
            format!("rf-path test: frame 0x41 tr 0 source {src}"),
            format!("rf-path test: frame 0x41 tr 1 source {src}"),
            format!("rf-path test: frame 0x00 tr 0 source {src}"),
            "rf-path test latches 0x01 0x02 0x03".to_string(),
            format!("rf-path test: frame 0x00 tr 0 source {src}"),
            "rf-path test latches 0x01 0x02 0x04".to_string(),
            format!("rf-path test: frame 0x00 tr 0 source {src}"),
            "rf-path test latches 0x01 0x02 0x04".to_string(),
        ]
    );
}

/// 0127 (a): RF_PATH_TEST's 5-byte form, measurement builds only: [frame, T/R state, PD13, PG2,
/// PG5]. 3 or 4 bytes get 17; a T/R state other than 0 gets 48 before any write; it is always a
/// test state (frame 0 included) and writes the three latches after chain A; its log line is
/// followed by "rf-path test latches ..." (spec f9a9650a); after it the server reports the latches written (the board then
/// refuses every arm with NOT_CALIBRATED, ATU_STATE 5, until the next start). T-A1-111's host
/// part.
#[cfg(feature = "measurement")]
#[test]
fn rf_path_test_5_byte_form_writes_the_atu_latches_and_is_always_a_test_state_0127() {
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    w.rf_on = true;
    s.network_up(0);
    for (id, p) in [(10, &[0, 0, 1][..]), (11, &[0, 0, 1, 2][..]), (12, &[0, 0, 1, 2, 3, 4][..])] {
        assert_eq!(w.call(&mut s, HOST, &req(id, Command::RfPathTest, p), 1000 + id as u64).unwrap().1, Status::Malformed, "{} bytes", p.len());
    }
    assert_eq!(authed(&mut w, &mut s, HOST, 20, Command::RfPathTest, &[0, 1, 0x05, 0x80, 0x01], 2000).0, Status::InvalidConfig, "T/R 1 in the 5-byte form");
    assert!(w.rf_log.is_empty() && w.rf_latches.is_empty() && !s.atu_latches_written(), "nothing written");
    // The refusals of 0125 apply unchanged, before any write.
    w.armed = true;
    assert_eq!(authed(&mut w, &mut s, HOST, 25, Command::RfPathTest, &[0, 0, 0x05, 0x80, 0x01], 2500).0, Status::Armed);
    w.armed = false;
    assert!(w.rf_latches.is_empty());
    // Frame 0, T/R 0: a test state, not an end; the latches written after chain A.
    let (st, r) = authed(&mut w, &mut s, HOST, 30, Command::RfPathTest, &[0, 0, 0x05, 0x80, 0x01], 3000);
    assert_eq!((st, r.len()), (Status::Ok, 8));
    assert_eq!(w.rf_log, [Some((0, false))]);
    assert_eq!(w.rf_latches, [[0x05, 0x80, 0x01]]);
    assert!(s.rf_path_active() && s.atu_latches_written());
    // Again: chain A and the latches again, the 2 s restarted.
    authed(&mut w, &mut s, HOST, 40, Command::RfPathTest, &[0x41, 0, 0x06, 0x00, 0xFF], 4000);
    assert_eq!(w.rf_latches, [[0x05, 0x80, 0x01], [0x06, 0x00, 0xFF]]);
    // The end (2-byte frame 0, T/R 0) leaves the latches as they are, and the flag set.
    authed(&mut w, &mut s, HOST, 50, Command::RfPathTest, &[0, 0], 5000);
    assert!(!s.rf_path_active() && s.atu_latches_written());
    assert_eq!(w.rf_latches.len(), 2, "no latch written at the end");
    let log = w.call(&mut s, HOST, &req(60, Command::ReadLog, &[0, 0, 0, 0]), 6000).unwrap().2;
    let texts: Vec<_> = mgmt::payload::log_entries(&log).map(|e| String::from_utf8(e.unwrap().text.to_vec()).unwrap()).collect();
    let (a, b, c, d) = (HOST.0[0], HOST.0[1], HOST.0[2], HOST.0[3]);
    let at = |t: &str| texts.iter().position(|x| x == t).unwrap_or_else(|| panic!("{t}: {texts:?}"));
    let first = at(&format!("rf-path test: frame 0x00 tr 0 source {a}.{b}.{c}.{d}:{}", HOST.1));
    assert_eq!(texts[first + 1], "rf-path test latches 0x05 0x80 0x01", "the next entry");
    let second = at(&format!("rf-path test: frame 0x41 tr 0 source {a}.{b}.{c}.{d}:{}", HOST.1));
    assert_eq!(texts[second + 1], "rf-path test latches 0x06 0x00 0xff");
    assert!(texts.iter().all(|t| t.len() <= g7250_safety::logring::TEXT), "every entry whole");
}

#[test]
fn a_repeat_answered_from_the_stored_reply_does_not_refresh_the_write_session_t_a1_50() {
    // T-A1-50 (A1.4, A1.10): host A opens the write session at 0 and repeats the same request
    // at 4 s, answered from the stored reply; B's write gets 35 before 60 s and is accepted after
    // 60 s idle counted from 0, not from the repeat.
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    let b_host = ([192, 168, 1, 9], 40_000);
    let ch = w.call(&mut s, HOST, &req(1, Command::GetChallenge, &[]), 0).unwrap().2;
    let ch: [u8; 16] = ch.try_into().unwrap();
    // The row's request: an authenticated SET_CONFIG, executed once.
    use g7250_proto::mgmt::payload::Config;
    let mut cb = [0u8; 256];
    let cn = Config { max_tx_time_ms: Some(60_000), ..Default::default() }.encode(&mut cb).unwrap();
    let mut b = [0u8; 1000];
    let n = mgmt::build_request(&mut b, 2, Command::SetConfig, &cb[..cn], Some((&[7; 32], &ch))).unwrap();
    let _ = s.take_effects();
    let first = w.call(&mut s, HOST, &b[..n], 1).unwrap();
    assert_eq!(first.1, Status::Ok);
    assert!(s.take_effects().iter().any(|e| matches!(e, Effect::SetConfig(..))), "executed");
    s.reply_sent(HOST, 1);
    let again = w.call(&mut s, HOST, &b[..n], 4_000).unwrap();
    assert_eq!((again.0, again.1, &again.2), (first.0, first.1, &first.2), "the stored reply");
    assert_eq!(s.stats.mgmt_repeats, 1);
    assert!(s.take_effects().is_empty(), "the repeat is not executed again");
    s.reply_sent(HOST, 4_000);
    assert_eq!(authed(&mut w, &mut s, b_host, 30, Command::ClearLog, &[], 59_990).0, Status::Busy, "35 before 60 s");
    assert_eq!(authed(&mut w, &mut s, b_host, 40, Command::ClearLog, &[], 60_000).0, Status::Ok, "60 s from 1, not from 4 000");
}

#[test]
fn the_write_session_is_kept_only_by_a_verified_request_of_the_holder_and_end_write_session_rules_t_a1_15() {
    // T-A1-15 (A1.10), its host part: IDENTIFY, GET_CHALLENGE and a wrong HMAC from the holder do
    // not keep the session open; an invalid SET_CONFIG of the holder (48) still holds it; after
    // its END_WRITE_SESSION another host's write is accepted; END_WRITE_SESSION with none held
    // gets 0; another host's END_WRITE_SESSION gets 35 and the holder keeps it.
    let b_host = ([192, 168, 1, 9], 40_000);
    let c_host = ([192, 168, 1, 10], 40_000);
    // (a), (b): reads and a wrong HMAC every 30 s do not refresh.
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    assert_eq!(authed(&mut w, &mut s, HOST, 10, Command::ClearLog, &[], 0).0, Status::Ok);
    let _ = w.call(&mut s, HOST, &req(20, Command::Identify, &[]), 30_000);
    let _ = w.call(&mut s, HOST, &req(21, Command::GetChallenge, &[]), 30_000);
    // A request signed with another key: 33, and no refresh.
    let ch = w.call(&mut s, HOST, &req(22, Command::GetChallenge, &[]), 30_100).unwrap().2;
    let ch: [u8; 16] = ch.try_into().unwrap();
    let mut bb = [0u8; 1000];
    let n = mgmt::build_request(&mut bb, 23, Command::ClearLog, &[], Some((&[8; 32], &ch))).unwrap();
    assert_eq!(w.call(&mut s, HOST, &bb[..n], 30_101).unwrap().1, Status::AuthFailed);
    // Other unauthenticated requests: GET_STATS, and a write without a trailer (32).
    let _ = w.call(&mut s, HOST, &req(24, Command::GetStats, &[]), 30_200);
    assert_eq!(w.call(&mut s, HOST, &req(25, Command::ClearLog, &[]), 30_300).unwrap().1, Status::AuthRequired);
    assert_eq!(authed(&mut w, &mut s, b_host, 30, Command::ClearLog, &[], 60_001).0, Status::Ok, "idle for 60 s since 1");
    // (c): an invalid SET_CONFIG of the holder gets 48 and holds the session; END_WRITE_SESSION frees it.
    let mut s = Server::new();
    use g7250_proto::mgmt::payload::Config;
    let mut cb = [0u8; 256];
    let n = Config { default_level: Some(9), ..Default::default() }.encode(&mut cb).unwrap();
    assert_eq!(authed(&mut w, &mut s, HOST, 10, Command::SetConfig, &cb[..n], 0).0, Status::InvalidConfig);
    assert_eq!(authed(&mut w, &mut s, b_host, 20, Command::ClearLog, &[], 1_000).0, Status::Busy);
    assert_eq!(authed(&mut w, &mut s, HOST, 30, Command::EndWriteSession, &[], 2_000).0, Status::Ok);
    assert_eq!(authed(&mut w, &mut s, b_host, 40, Command::ClearLog, &[], 3_000).0, Status::Ok);
    // (d): END_WRITE_SESSION with none held: 0; another host's write straight after: accepted.
    let mut s = Server::new();
    assert_eq!(authed(&mut w, &mut s, b_host, 10, Command::EndWriteSession, &[], 0).0, Status::Ok);
    assert_eq!(authed(&mut w, &mut s, c_host, 20, Command::ClearLog, &[], 10).0, Status::Ok);
    // (e): A holds; B's END_WRITE_SESSION gets 35 and A keeps it.
    let mut s = Server::new();
    assert_eq!(authed(&mut w, &mut s, HOST, 10, Command::ClearLog, &[], 0).0, Status::Ok);
    assert_eq!(authed(&mut w, &mut s, b_host, 20, Command::EndWriteSession, &[], 100).0, Status::Busy);
    assert_eq!(authed(&mut w, &mut s, c_host, 30, Command::ClearLog, &[], 200).0, Status::Busy, "the holder kept it");
}

#[test]
fn with_no_secret_every_authenticated_command_gets_32_or_17_never_runs_and_the_first_secret_then_gets_0_t_a1_99() {
    // T-A1-99 (A1.10; 0080): with no secret, every command marked "yes" in the Auth column gets
    // 32 with and without an HMAC trailer (17 first where its empty payload is malformed, 0056),
    // never 34, and is not executed; SET_FIRST_SECRET in the window after them gets 0.
    let mut s = Server::new();
    let mut w = World::new();
    s.network_up(0);
    let _ = s.take_effects();
    let ch: [u8; 16] = w.call(&mut s, HOST, &req(1, Command::GetChallenge, &[]), 0).unwrap().2.try_into().unwrap();
    let mut b = [0u8; 1000];
    let (mut id, mut t, mut thirty_twos) = (100u32, 10u64, 0u32);
    for c in Command::ALL.iter().copied().filter(|c| c.needs_auth() && *c != Command::SetFirstSecret) {
        for trailer in [None, Some((&[1u8; 32], &ch))] {
            let n = mgmt::build_request(&mut b, id, c, &[], trailer).unwrap();
            let st = w.call(&mut s, HOST, &b[..n], t).unwrap_or_else(|| panic!("{c:?} trailer {}: no reply", trailer.is_some())).1;
            // A release answers SET_MEASUREMENT_FLAG with 16, in the framing group before 32
            // (Table A1-2 0x0070; 0105).
            let release_16 = c == Command::SetMeasurementFlag && st == Status::UnknownCommand && !cfg!(feature = "measurement");
            // RF_PATH_TEST (0x0071; 0125 (a)) likewise: 16 in a release, and in a measurement
            // build whose board does not drive the outputs (this World's, rf_on false).
            let rf_path_16 = c == Command::RfPathTest && st == Status::UnknownCommand;
            assert!(matches!(st, Status::AuthRequired | Status::Malformed) || release_16 || rf_path_16,"{c:?} trailer {}: {st:?}", trailer.is_some());
            // An empty payload is well formed for these (Table M-1): 32, never 17.
            if [Command::EndWriteSession, Command::FactoryReset, Command::Restart, Command::ClearLog, Command::UpdateVerify, Command::UpdateAbort, Command::Rollback, Command::ClearCalibration].contains(&c) {
                assert_eq!(st, Status::AuthRequired, "{c:?} trailer {}", trailer.is_some());
            }
            thirty_twos += (st == Status::AuthRequired) as u32;
            assert!(s.take_effects().is_empty(), "{c:?}: not executed");
            id += 1;
            t += 100; // under the 20 replies per second per source (A1.10)
        }
    }
    assert!(thirty_twos > 0);
    assert_eq!(s.stats.mgmt_auth_failures, 0, "a 32 is no authentication failure");
    assert_eq!(w.call(&mut s, HOST, &req(id, Command::SetFirstSecret, &[7; 32]), t).unwrap().1, Status::Ok, "the window is still open");
    // The retransmission of a FACTORY_RESET that arrives after its reset (a new server, no secret):
    // 32, not executed, counted in mg_auth_required.
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    let ch: [u8; 16] = w.call(&mut s, HOST, &req(1, Command::GetChallenge, &[]), 0).unwrap().2.try_into().unwrap();
    let d = signed(2, Command::FactoryReset, &[], &[7; 32], &ch);
    assert_eq!(w.call(&mut s, HOST, &d, 10).unwrap().1, Status::Ok);
    assert!(s.take_effects().iter().any(|e| matches!(e, Effect::FactoryReset)));
    let mut s = Server::new();
    w.secret = None;
    s.network_up(0);
    let before = s.stats.mg_auth_required;
    assert_eq!(w.call(&mut s, HOST, &d, 500).unwrap().1, Status::AuthRequired, "the retransmission after the reset");
    assert!(s.take_effects().is_empty(), "not executed");
    assert_eq!(s.stats.mg_auth_required, before + 1);
}

#[test]
fn while_armed_only_restart_and_factory_reset_drop_the_arm_every_other_request_leaves_it_t_a1_02() {
    // T-A1-02 (A1.9; A3.2): no request keys or arms (no effect does either); of the commands with
    // an empty payload, only RESTART and FACTORY_RESET drop the arm (the board unkeys and disarms
    // on their effect); every other request, with an empty payload, leaves TX_STATE and
    // TX_ARM_STATE as they are (no disarm, restart or reset effect). SET_CONFIG's items are the
    // test above (0126); SWITCH_LEVEL has no level 2 in this build.
    let mut s = Server::new();
    let mut w = World::new();
    s.network_up(0);
    w.secret = Some([7; 32]);
    w.armed = true;
    let _ = s.take_effects();
    let mut t = 0u64;
    for (i, c) in Command::ALL.iter().copied().enumerate() {
        let (st, _) = authed(&mut w, &mut s, HOST, 10 + 2 * i as u32, c, &[], t);
        t += 200;
        let fx = s.take_effects();
        let drops = fx.iter().any(|e| matches!(e, Effect::DisarmForMaintenance | Effect::DisarmForAddressChange | Effect::Restart(_) | Effect::FactoryReset));
        let want = matches!(c, Command::Restart | Command::FactoryReset);
        assert_eq!(drops, want, "{c:?} ({st:?}): {fx:?}");
        if want {
            assert_eq!(st, Status::Ok, "{c:?} is accepted while armed");
            // The reset ends this server; a new one for the rest, armed as before.
            s = Server::new();
            s.network_up(t);
        }
    }
}

#[test]
fn a_mode_change_that_keeps_the_address_is_answered_and_keeps_the_write_session_t_a1_100() {
    // T-A1-100 (A1.11; 0082): a SET_CONFIG from the holder that changes static into DHCP mode,
    // the address held, is answered (0) and the write session stays its own; the lease that then
    // keeps the address (the same address at the next request) leaves it too.
    use g7250_proto::mgmt::payload::Config;
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    let other = ([192, 168, 1, 9], 40_000);
    let mut b = [0u8; 256];
    let n = Config { address_mode: Some(0), ..Default::default() }.encode(&mut b).unwrap();
    assert_eq!(authed(&mut w, &mut s, HOST, 10, Command::SetConfig, &b[..n], 0).0, Status::Ok, "answered");
    assert_eq!(authed(&mut w, &mut s, other, 20, Command::ClearLog, &[], 1_000).0, Status::Busy, "the holder's session stays");
    // The lease: the same address and netmask at the next requests.
    let _ = w.call(&mut s, HOST, &req(30, Command::Identify, &[]), 2_000).unwrap();
    assert_eq!(authed(&mut w, &mut s, other, 40, Command::ClearLog, &[], 3_000).0, Status::Busy, "a same-address lease keeps it");
    assert_eq!(authed(&mut w, &mut s, HOST, 50, Command::ClearLog, &[], 4_000).0, Status::Ok, "and the holder still holds it");
}

/// One authenticated request signed with challenge `ch` and key `key`.
fn signed(id: u32, cmd: Command, payload: &[u8], key: &[u8; 32], ch: &[u8; 16]) -> Vec<u8> {
    let mut b = [0u8; 1000];
    let n = mgmt::build_request(&mut b, id, cmd, payload, Some((key, ch))).unwrap();
    b[..n].to_vec()
}

#[test]
fn challenges_are_per_host_and_once_a_replay_after_5_s_fails_and_a_failure_is_logged_t_a1_20_t_a1_21_t_a1_03() {
    // T-A1-20 (A1.10): two hosts on one IP each get their own challenge; a request with the other
    // host's challenge gets 33; a challenge works once. T-A1-21 (A1.4): a repeat within 5 s gets
    // the stored reply; after 5 s the same datagram is a replay and gets 33. T-A1-03: a failure
    // is logged with its source; a 32 is not.
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    let a = ([192, 168, 1, 5], 50_000);
    let b = ([192, 168, 1, 5], 50_001);
    let ch_a: [u8; 16] = w.call(&mut s, a, &req(1, Command::GetChallenge, &[]), 0).unwrap().2.try_into().unwrap();
    let ch_b: [u8; 16] = w.call(&mut s, b, &req(1, Command::GetChallenge, &[]), 0).unwrap().2.try_into().unwrap();
    assert_ne!(ch_a, ch_b, "each host its own challenge");
    assert_eq!(w.call(&mut s, b, &signed(2, Command::ClearLog, &[], &[7; 32], &ch_a), 10).unwrap().1, Status::AuthFailed, "B with A's challenge");
    let req_a = signed(2, Command::ClearLog, &[], &[7; 32], &ch_a);
    assert_eq!(w.call(&mut s, a, &req_a, 20).unwrap().1, Status::Ok);
    s.reply_sent(a, 20);
    // T-A1-21: the same datagram within 5 s: the stored reply (the last one of the host, A1.4);
    // after 5 s: a replay, 33.
    let repeats = s.stats.mgmt_repeats;
    assert_eq!(w.call(&mut s, a, &req_a, 3_000).unwrap().1, Status::Ok);
    assert_eq!(s.stats.mgmt_repeats, repeats + 1, "answered from the store");
    // 4 999 ms after the reply: still the stored reply.
    assert_eq!(w.call(&mut s, a, &req_a, 5_019).unwrap().1, Status::Ok);
    assert_eq!(s.stats.mgmt_repeats, repeats + 2, "4 999 ms: answered from the store");
    let fails = s.stats.mgmt_auth_failures;
    assert_eq!(w.call(&mut s, a, &req_a, 5_021).unwrap().1, Status::AuthFailed, "a replay after 5 s");
    assert_eq!(s.stats.mgmt_auth_failures, fails + 1);
    // A new request with the challenge already used: 33 (a challenge works once).
    assert_eq!(w.call(&mut s, a, &signed(3, Command::ClearLog, &[], &[7; 32], &ch_a), 5_100).unwrap().1, Status::AuthFailed, "a challenge works once");
    // T-A1-03: logged with its source; a 32 (no trailer) adds no such line.
    let log = log_texts(&mut w, &mut s, 6_000);
    // B's failure came before A's CLEAR_LOG; A's two later ones are there, with their source.
    assert!(log.iter().any(|t| t.contains("auth failure from 192.168.1.5:50000")), "{log:?}");
    let n = log.iter().filter(|t| t.contains("auth failure")).count();
    assert_eq!(w.call(&mut s, a, &req(40, Command::ClearLog, &[]), 7_000).unwrap().1, Status::AuthRequired);
    assert_eq!(log_texts(&mut w, &mut s, 8_000).iter().filter(|t| t.contains("auth failure")).count(), n, "a 32 is not logged as a failure");
}

#[test]
fn change_secret_never_carries_the_new_secret_in_clear_and_the_new_one_works_after_it_t_a1_22() {
    // T-A1-22 (A1.10): CHANGE_SECRET carries the masked new secret; the datagram does not contain
    // it; afterwards the new secret authenticates and the old one fails.
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    let ch: [u8; 16] = w.call(&mut s, HOST, &req(1, Command::GetChallenge, &[]), 0).unwrap().2.try_into().unwrap();
    let wire = mgmt::auth::change_secret_mask(&[7; 32], &ch, &[9; 32]);
    let d = signed(2, Command::ChangeSecret, &wire, &[7; 32], &ch);
    assert!(!d.windows(32).any(|x| x == [9u8; 32]), "the new secret is not on the wire");
    assert_eq!(w.call(&mut s, HOST, &d, 1).unwrap().1, Status::Ok);
    w.secret = Some([9; 32]);
    assert_eq!(authed(&mut w, &mut s, HOST, 10, Command::ClearLog, &[], 100).0, Status::Ok, "the new secret works");
    let ch: [u8; 16] = w.call(&mut s, HOST, &req(20, Command::GetChallenge, &[]), 200).unwrap().2.try_into().unwrap();
    assert_eq!(w.call(&mut s, HOST, &signed(21, Command::ClearLog, &[], &[7; 32], &ch), 201).unwrap().1, Status::AuthFailed, "the old one fails");
}

#[test]
fn while_another_host_holds_the_write_session_its_restart_is_accepted_but_factory_reset_and_set_config_get_35_t_a1_48() {
    // T-A1-48 (A1.10): A holds the write session; B's verified RESTART is accepted (a reset ends
    // the session anyway); B's FACTORY_RESET and SET_CONFIG get 35 and do nothing.
    use g7250_radio::mgmt::Effect;
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    let b = ([192, 168, 1, 9], 40_000);
    assert_eq!(authed(&mut w, &mut s, HOST, 10, Command::ClearLog, &[], 0).0, Status::Ok);
    let _ = s.take_effects();
    assert_eq!(authed(&mut w, &mut s, b, 20, Command::FactoryReset, &[], 1_000).0, Status::Busy);
    assert_eq!(authed(&mut w, &mut s, b, 30, Command::SetConfig, &[], 2_000).0, Status::Busy);
    assert!(s.take_effects().is_empty(), "nothing done");
    assert_eq!(authed(&mut w, &mut s, b, 40, Command::Restart, &[], 3_000).0, Status::Ok);
    assert!(matches!(s.take_effects().as_slice(), [Effect::Restart(_)]), "the reset follows");
}

#[test]
fn a_repeat_is_not_executed_twice_and_the_same_id_with_another_payload_is_executed_t_a1_14() {
    // T-A1-14 (A1.4): a repeat (same id, command and payload) gets the stored reply and is not
    // executed twice; the same id with another payload or command is executed with its own reply.
    use g7250_radio::mgmt::Effect;
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    let ch: [u8; 16] = w.call(&mut s, HOST, &req(1, Command::GetChallenge, &[]), 0).unwrap().2.try_into().unwrap();
    let mut b = [0u8; 1000];
    let n = mgmt::build_request(&mut b, 2, Command::Restart, &[], Some((&[7; 32], &ch))).unwrap();
    let _ = s.take_effects();
    assert_eq!(w.call(&mut s, HOST, &b[..n], 10).unwrap().1, Status::Ok);
    assert_eq!(s.take_effects().iter().filter(|e| matches!(e, Effect::Restart(_))).count(), 1);
    s.reply_sent(HOST, 10);
    assert_eq!(w.call(&mut s, HOST, &b[..n], 1_000).unwrap().1, Status::Ok);
    assert!(s.take_effects().is_empty(), "not executed twice");
    // The same id, another payload: executed with its own reply (ReadLog from entry 0 and 1).
    let repeats = s.stats.mgmt_repeats;
    let r0 = w.call(&mut s, HOST, &req(20, Command::ReadLog, &[0, 0, 0, 0]), 2_000).unwrap();
    let r1 = w.call(&mut s, HOST, &req(20, Command::ReadLog, &[0, 0, 0, 1]), 2_100).unwrap();
    assert_eq!((r0.1, r1.1), (Status::Ok, Status::Ok));
    // The same id, another command.
    let r2 = w.call(&mut s, HOST, &req(20, Command::GetStats, &[]), 2_200).unwrap();
    assert_eq!(r2.1, Status::Ok);
    assert!(mgmt::payload::stats(&r2.2).next().is_some(), "its own reply, the stats");
    assert_eq!(s.stats.mgmt_repeats, repeats, "none of them a repeat");
}

#[test]
fn the_factory_region_is_0_and_a_region_change_in_a_session_while_armed_is_57_t_a1_17_t_a1_32() {
    // T-A1-17 (0039): the factory default is region 0. T-A1-32 (A1.6 C-6): a region change while a
    // P2 session runs and TX is armed gets 57 (the session's code first).
    use g7250_proto::mgmt::payload::Config;
    let enc = |c: &Config| {
        let mut b = [0u8; 256];
        let n = c.encode(&mut b).unwrap();
        b[..n].to_vec()
    };
    assert_eq!(Config::factory().region, Some(0));
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    w.config = enc(&Config::factory());
    let got = Config::decode(&w.call(&mut s, HOST, &req(1, Command::GetConfig, &[]), 0).unwrap().2).unwrap();
    assert_eq!(got.region, Some(0), "GET_CONFIG of the factory state");
    w.p2 = true;
    w.armed = true;
    let _ = s.take_effects();
    assert_eq!(authed(&mut w, &mut s, HOST, 10, Command::SetConfig, &enc(&Config { region: Some(1), ..Default::default() }), 100).0, Status::P2SessionRuns);
    assert!(s.take_effects().is_empty());
}

#[test]
fn update_status_while_armed_is_answered_and_every_other_update_command_gets_50_t_a1_33() {
    // T-A1-33 (A1.8): while armed (and keyed), UPDATE_STATUS is answered with 0 and changes nothing;
    // every other update command gets 50 and nothing changes.
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    assert_eq!(authed(&mut w, &mut s, HOST, 10, Command::UpdateBegin, &package(1300, 2), 0).0, Status::Ok);
    let _ = s.take_effects();
    w.armed = true;
    assert_eq!(w.call(&mut s, HOST, &req(20, Command::UpdateStatus, &[]), 100).unwrap().1, Status::Ok);
    for (i, (cmd, payload)) in [(Command::UpdateBlock, block(0, &[0; 512])), (Command::UpdateVerify, vec![]), (Command::UpdateActivate, vec![0]), (Command::UpdateAbort, vec![])].into_iter().enumerate() {
        assert_eq!(authed(&mut w, &mut s, HOST, 30 + 10 * i as u32, cmd, &payload, 200 + 100 * i as u64).0, Status::Armed, "{cmd:?}");
    }
    assert!(s.take_effects().is_empty());
    assert_eq!((w.up.received, w.up.verified), (0, false), "nothing received, nothing verified");
}

#[test]
fn a_tag_9_or_10_in_a_build_without_s2_and_t3_is_62_and_get_config_and_get_calibration_hold_none_t_a1_64_t_a1_96() {
    // T-A1-64 (A1.12 item 4; 0039, 0094): SET_CONFIG with tag 9 or tag 10 in a build that does not
    // hold P-PWR-2 gets 62 and changes nothing. T-A1-96 (0074): GET_CONFIG holds no tag 9 or 10;
    // with no calibration set GET_CALIBRATION is 37 zero bytes.
    use g7250_proto::mgmt::payload::Config;
    let enc = |c: &Config| {
        let mut b = [0u8; 256];
        let n = c.encode(&mut b).unwrap();
        b[..n].to_vec()
    };
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    w.config = enc(&Config::factory());
    let _ = s.take_effects();
    // A build holding S2 and T3 (the emulator keying build): the next test.
    if g7250_radio::calset::build_s2_t3().is_some() {
        return;
    }
    for (i, c) in [Config { pa_temp_t3: Some(700), ..Default::default() }, Config { swr_s2_x100: Some(250), ..Default::default() }, Config { swr_s2_x100: Some(250), pa_temp_t3: Some(700), ..Default::default() }].iter().enumerate() {
        assert_eq!(authed(&mut w, &mut s, HOST, 10 + 10 * i as u32, Command::SetConfig, &enc(c), 100 * i as u64).0, Status::NeedsCalibration);
        assert!(s.take_effects().is_empty(), "nothing stored");
    }
    let p = w.call(&mut s, HOST, &req(50, Command::GetConfig, &[]), 1_000).unwrap().2;
    assert!(mgmt::tlv::iter(&p).all(|t| !matches!(t.unwrap().0, 9 | 10)), "no tag 9 or 10");
    let c = Config::decode(&p).unwrap();
    assert_eq!((c.swr_s2_x100, c.pa_temp_t3), (None, None));
    assert_eq!(w.call(&mut s, HOST, &req(51, Command::GetCalibration, &[]), 1_100).unwrap().2, vec![0u8; 37]);
    // T-A1-96: the reply to an accepted SET_CONFIG holds no tag 9 or 10 either.
    let (st, p) = authed(&mut w, &mut s, HOST, 60, Command::SetConfig, &enc(&Config { max_tx_time_ms: Some(60_000), ..Default::default() }), 2_000);
    assert_eq!(st, Status::Ok);
    assert!(mgmt::tlv::iter(&p).all(|t| !matches!(t.unwrap().0, 9 | 10)), "SET_CONFIG reply: no tag 9 or 10");
    // T-A1-96: "whatever the calibration set": GET_CONFIG with a set present holds none either.
    let set = {
        let mut b = vec![0x11u8; 32];
        b.extend_from_slice(&1u32.to_be_bytes());
        b.push(0);
        b
    };
    let id = w.id;
    let mut rng = |c: &mut [u8; 16]| {
        *c = [3; 16];
        true
    };
    let mut up = Model::default();
    let mut ctx = Ctx { config: &w.config, calibration: &set, ..common::ctx(3_000, &id, &mut rng, &mut up) };
    let mut out = [0u8; mgmt::MAX_REPLY];
    let n = s.handle(HOST, &req(70, Command::GetConfig, &[]), &mut ctx, &mut out).unwrap();
    let r = mgmt::parse_reply(&out[..n]).unwrap();
    assert_eq!(r.status, Some(Status::Ok));
    assert!(mgmt::tlv::iter(r.payload).all(|t| !matches!(t.unwrap().0, 9 | 10)), "GET_CONFIG with a set: no tag 9 or 10");
}

#[test]
fn unarmed_with_no_update_return_to_stock_and_vendor_recovery_get_56_and_change_nothing_t_a1_53() {
    // T-A1-53 (A1.8a items 2, 4; 0028): otherwise both get 56 and change nothing.
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    let _ = s.take_effects();
    assert_eq!(authed(&mut w, &mut s, HOST, 10, Command::ReturnToStock, &[], 0).0, Status::NotSupported);
    assert_eq!(authed(&mut w, &mut s, HOST, 20, Command::EnterVendorRecovery, &[], 100).0, Status::NotSupported);
    assert!(s.take_effects().is_empty());
    assert!(!w.up.began);
}

#[test]
fn an_update_begun_with_the_downgrade_flag_is_logged_as_a_downgrade_t_a1_06() {
    // T-A1-06 (A1.8): an older image is accepted with the downgrade flag, and logged as such (the
    // refusal without it, 52, is the update crate's: crates/update tests).
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    let mut d = package(1300, 2);
    d[0] = mgmt::payload::BEGIN_DOWNGRADE;
    assert_eq!(authed(&mut w, &mut s, HOST, 10, Command::UpdateBegin, &d, 0).0, Status::Ok);
    let log = log_texts(&mut w, &mut s, 100);
    assert!(log.iter().any(|t| t.contains("update begun by 192.168.1.5:50000: version 0.1.2 (downgrade), slot B")), "{log:?}");
    // Without the flag the line says nothing of a downgrade.
    let mut s = Server::new();
    let mut w2 = World::new();
    w2.secret = Some([7; 32]);
    assert_eq!(authed(&mut w2, &mut s, HOST, 10, Command::UpdateBegin, &package(1300, 2), 0).0, Status::Ok);
    let log = log_texts(&mut w2, &mut s, 100);
    assert!(log.iter().any(|t| t.contains("version 0.1.2, slot B")), "{log:?}");
}

#[test]
fn set_config_while_armed_with_no_item_that_drops_the_arm_is_50_and_changes_nothing_t_a1_02_t_a1_110() {
    // 0126 (A1.9; B2.3 "Flash work"; T-A1-02, T-A1-110): armed or keyed, a SET_CONFIG with no C-3
    // item, no C-1 address or netmask change and no C-7 closure gets 50, writes nothing and leaves
    // the TX state alone (no disarm effect); one with a C-3 item drops the arm (MAINTENANCE) and
    // then writes the whole request, its other items included.
    use g7250_proto::mgmt::payload::Config;
    let mut s = Server::new();
    let mut w = World::new();
    s.network_up(0);
    w.secret = Some([7; 32]);
    w.armed = true;
    let old = w.call(&mut s, HOST, &req(1, Command::GetConfig, &[]), 0).unwrap().2;
    s.take_effects();
    let mut b = [0u8; 256];
    let mut id = 10;
    let mut refused = |w: &mut World, s: &mut Server, c: Config, what: &str| {
        let n = c.encode(&mut b).unwrap();
        id += 10;
        assert_eq!(authed(w, s, HOST, id, Command::SetConfig, &b[..n], id as u64 * 100).0, Status::Armed, "{what}");
        assert!(s.take_effects().is_empty(), "{what}: no disarm, no store write");
        assert_eq!(w.call(s, HOST, &req(id + 1, Command::GetConfig, &[]), id as u64 * 100 + 1).unwrap().2, old, "{what}: unchanged");
    };
    // Only a C-2 default level: 50, also with a value that the value checks would refuse (50
    // comes before the command-specific codes, Table A1-3).
    refused(&mut w, &mut s, Config { default_level: Some(1), ..Default::default() }, "C-2 alone");
    refused(&mut w, &mut s, Config { default_level: Some(2), ..Default::default() }, "C-2 invalid");
    // Only a C-7 allow-list: level 1 has no TCI connection, so it closes none.
    let mut allow = Config { allow_count: Some(1), ..Default::default() };
    allow.allow[0] = ([192, 168, 1, 0], 24);
    refused(&mut w, &mut s, allow, "C-7, no closure");
    // A gateway alone is no address or netmask change; the same address as now is no change.
    refused(&mut w, &mut s, Config { gateway: Some([192, 168, 1, 254]), ..Default::default() }, "gateway alone");
    let cur = Config::decode(&old).unwrap();
    refused(&mut w, &mut s, Config { address_mode: cur.address_mode, ..Default::default() }, "the same address mode");
    // The test is the address or netmask in use (0126 answer; A1.11, 0082): a change into DHCP
    // mode keeps the address held, so it is none; static with the address and netmask in use
    // (the leased one made static) is none either.
    refused(&mut w, &mut s, Config { address_mode: Some(0), ..Default::default() }, "into DHCP mode");
    refused(&mut w, &mut s, Config { address_mode: Some(1), address: Some(OWN), netmask: Some(MASK), ..Default::default() }, "static with the address in use");
    // C-2 with a C-3 item: MAINTENANCE first, then both written, status 0.
    let n = Config { default_level: Some(1), max_tx_time_ms: Some(60_000), ..Default::default() }.encode(&mut b).unwrap();
    assert_eq!(authed(&mut w, &mut s, HOST, 200, Command::SetConfig, &b[..n], 20_000).0, Status::Ok);
    let e = s.take_effects();
    assert_eq!(e[0], Effect::DisarmForMaintenance);
    let Effect::SetConfig(v, c3) = &e[1] else { panic!("{e:?}") };
    let written = Config::decode(v).unwrap();
    assert_eq!((written.default_level, written.max_tx_time_ms, *c3), (Some(1), Some(60_000), true));
    // A C-3 item unchanged still drops the arm (any C-3 item, changed or not).
    let n = Config { max_tx_time_ms: cur.max_tx_time_ms.or(Some(60_000)), ..Default::default() }.encode(&mut b).unwrap();
    assert_eq!(authed(&mut w, &mut s, HOST, 210, Command::SetConfig, &b[..n], 21_000).0, Status::Ok);
    assert_eq!(s.take_effects()[0], Effect::DisarmForMaintenance);
    // A C-3 item with a change into DHCP mode: the arm drops, as MAINTENANCE (the address in use
    // stays), and the network part is applied after the reply.
    let n = Config { address_mode: Some(0), max_tx_time_ms: Some(60_000), ..Default::default() }.encode(&mut b).unwrap();
    assert_eq!(authed(&mut w, &mut s, HOST, 215, Command::SetConfig, &b[..n], 21_500).0, Status::Ok);
    let e = s.take_effects();
    assert_eq!(e[0], Effect::DisarmForMaintenance, "{e:?}");
    // Static with another address than the one in use: SESSION_CHANGED, then written.
    let n = Config { address_mode: Some(1), address: Some([192, 168, 1, 77]), netmask: Some([255, 255, 255, 0]), ..Default::default() }.encode(&mut b).unwrap();
    assert_eq!(authed(&mut w, &mut s, HOST, 220, Command::SetConfig, &b[..n], 22_000).0, Status::Ok);
    let e = s.take_effects();
    assert_eq!(e[0], Effect::DisarmForAddressChange);
    assert!(matches!(e[1], Effect::SetConfig(..)));
    // Unarmed: C-2 alone is written, no disarm.
    w.armed = false;
    let n = Config { default_level: Some(1), ..Default::default() }.encode(&mut b).unwrap();
    assert_eq!(authed(&mut w, &mut s, HOST, 230, Command::SetConfig, &b[..n], 23_000).0, Status::Ok);
    assert!(matches!(s.take_effects().as_slice(), [Effect::SetConfig(..)]));
}

#[test]
fn reply_caps_count_replies_sent_and_each_drop_once_t_a1_42() {
    // T-A1-42 (A1.10 "Total reply caps", 402ecbd8; Table M-6): every limit counts replies sent; a
    // request dropped by one limit takes no place under the others and is counted once,
    // mg_rate_drop for the per-source limit, mg_cap_drop for a total cap.
    let src = |i: u16| ([192, 168, 1, 100 + (i % 10) as u8], 40000 + i);
    // (b) Ten sources inside the subnet, ten IDENTIFY each within 0.5 s: 50 replies, 50 drops by
    // the IDENTIFY cap; the 100/s total still has 50 places for the rest: three other hosts' 16
    // GET_STATS each all get replies.
    let mut s = Server::new();
    let mut w = World::new();
    s.network_up(0);
    let mut sent = 0;
    for k in 0..100u16 {
        sent += w.call(&mut s, src(k % 10), &req(1000 + k as u32, Command::Identify, &[]), k as u64 * 5).is_some() as usize;
    }
    assert_eq!((sent, s.stats.mgmt_dropped_cap, s.stats.mgmt_dropped_rate), (50, 50, 0));
    let mut other = 0;
    for k in 0..48u16 {
        let h = ([192, 168, 1, 50 + (k % 3) as u8], 50000);
        other += w.call(&mut s, h, &req(2000 + k as u32, Command::GetStats, &[]), 500 + k as u64).is_some() as usize;
    }
    assert_eq!(other, 48, "50 places stay free for everything else");
    // (a) Above the 100/s total: mg_cap_drop, not mg_rate_drop. Six sources, 20 GET_STATS each
    // within one second (none over its 20).
    let mut s = Server::new();
    s.network_up(0);
    let mut sent = 0;
    for k in 0..120u16 {
        sent += w.call(&mut s, ([192, 168, 1, 60 + (k % 6) as u8], 50000), &req(3000 + k as u32, Command::GetStats, &[]), k as u64 * 5).is_some() as usize;
    }
    assert_eq!((sent, s.stats.mgmt_dropped_cap, s.stats.mgmt_dropped_rate), (100, 20, 0));
    // Outside the subnet IDENTIFY gets at most 10 per second, the excess in mg_cap_drop.
    let mut s = Server::new();
    s.network_up(0);
    let mut sent = 0;
    for k in 0..30u16 {
        sent += w.call(&mut s, ([10, 9, 8, 7], 40000 + k), &req(4000 + k as u32, Command::Identify, &[]), k as u64 * 10).is_some() as usize;
    }
    assert_eq!((sent, s.stats.mgmt_dropped_cap), (10, 20));
    // 200 sources inside the subnet at 10/s each for one second (2000 IDENTIFY): at most 50
    // replies, every request either answered or counted once.
    let mut s = Server::new();
    s.network_up(0);
    let mut sent = 0;
    for k in 0..2000u32 {
        let i = (k % 200) as u16;
        sent += w.call(&mut s, ([192, 168, 1, 100 + (i % 100) as u8], 40000 + i), &req(10_000 + k, Command::Identify, &[]), k as u64 / 2).is_some() as u64;
    }
    assert!(sent <= 50, "{sent}");
    assert_eq!(sent + s.stats.mgmt_dropped_cap + s.stats.mgmt_dropped_rate, 2000);
}

#[test]
fn while_link_local_a_routable_source_gets_the_identify_total_not_the_outside_cap_0111_t_a1_42() {
    // 0111 item 3 (A1.10): while the radio uses a link-local address every source counts as
    // inside its own subnet, so the cap of 10 per second outside the subnet does not apply; the
    // IDENTIFY total of 50 per second and the 20 per second per source do. Emu's T-A1-42 burst
    // on c6aaa53c: 20 sources 10.99.0.20:33200-33219, two IDENTIFY each within 26 ms.
    let burst = |w: &mut World, s: &mut Server| {
        let mut sent = 0;
        for round in 0..2u32 {
            for i in 0..20u16 {
                let t = 17_450 + round as u64 * 25 + i as u64 / 10;
                sent += w.call(s, ([10, 99, 0, 20], 33_200 + i), &req(51_230 + round * 100 + i as u32, Command::Identify, &[]), t).is_some() as usize;
            }
        }
        sent
    };
    // Link-local: no outside cap. The per-source table holds 16 sources; the other 4 share the
    // window of the sources without an entry (20 per second; fw-m2's R1 on db1c2f94, 0133
    // proposed): all 40 answered, nothing dropped. (On c6aaa53c, before the shared window, the 4
    // got no reply: emu's run.)
    let mut s = Server::new();
    let mut w = World::new();
    w.own = [169, 254, 7, 9];
    s.network_up(0);
    assert_eq!(burst(&mut w, &mut s), 40, "link-local: no outside cap, and no one locked out");
    assert_eq!((s.stats.mgmt_dropped_cap, s.stats.mgmt_dropped_rate), (0, 0));
    // Two more rounds in the same second: the IDENTIFY total stops at 50 (40 + 10), the rest in
    // mg_cap_drop; none over a per-source limit.
    let mut more = 0;
    for round in 0..2u32 {
        for i in 0..20u16 {
            let id = 60_000 + round * 100 + i as u32;
            more += w.call(&mut s, ([10, 99, 0, 20], 33_200 + i), &req(id, Command::Identify, &[]), 17_600 + round as u64 * 20 + i as u64).is_some() as usize;
        }
    }
    assert_eq!((more, s.stats.mgmt_dropped_cap, s.stats.mgmt_dropped_rate), (10, 30, 0), "the IDENTIFY total of 50 per second");
    // One second after the first replies the window has passed: answered again.
    assert!(w.call(&mut s, ([10, 99, 0, 20], 33_200), &req(61_000, Command::Identify, &[]), 18_451).is_some());
    // A per-source limit still holds: one source, 25 IDENTIFY within one second, 20 answered.
    let mut s = Server::new();
    s.network_up(0);
    let mut one = 0;
    for k in 0..25u32 {
        one += w.call(&mut s, ([10, 99, 0, 20], 33_250), &req(70_000 + k, Command::Identify, &[]), 30_000 + k as u64 * 10).is_some() as usize;
    }
    assert_eq!((one, s.stats.mgmt_dropped_rate), (20, 5), "20 per second per source");
    // The same burst with a static address in another subnet (0111 item 2): the outside cap,
    // 10 of the 40 answered, 30 in mg_cap_drop.
    let mut s = Server::new();
    let mut w = World::new();
    s.network_up(0);
    assert_eq!(burst(&mut w, &mut s), 10, "static address: the cap of 10 per second outside");
    assert_eq!(s.stats.mgmt_dropped_cap, 30);
}

#[test]
fn sixteen_hosts_holding_the_per_source_table_lock_out_no_other_host_r1() {
    // fw-m2's R1 on db1c2f94: 16 (spoofed) hosts in the subnet at one request a second each keep
    // every entry of the per-source table busy, under every cap; a 17th host (g7250ctl, or the P2
    // owner: spec 0e5cc22, no exemption) is still answered, under the shared window of the
    // untracked sources, and none of its requests is dropped below 20 per second.
    let mut s = Server::new();
    let mut w = World::new();
    s.network_up(0);
    let host = ([192, 168, 1, 77], 50_077);
    let (mut asked, mut answered) = (0, 0);
    for t in 0..3_000u64 {
        if t % 1000 < 16 {
            let k = (t % 1000) as u8;
            assert!(w.call(&mut s, ([192, 168, 1, 100 + k], 40_000), &req(1_000_000 + t as u32, Command::GetConfig, &[]), t).is_some(), "the 16 at {t}");
        }
        if t % 100 == 50 {
            asked += 1;
            answered += w.call(&mut s, host, &req(2_000_000 + t as u32, Command::GetConfig, &[]), t).is_some() as usize;
        }
    }
    assert_eq!((asked, answered), (30, 30), "the 17th host: 10 a second, every one answered");
    assert_eq!((s.stats.mgmt_dropped_rate, s.stats.mgmt_dropped_cap), (0, 0));
}

#[test]
fn an_icmp_port_unreachable_for_the_owner_s_port_is_counted_and_logged_once_and_the_session_stays_t_b11_09() {
    // T-B11-09 (B11.9, B11.10; 0020 §28): with the hardware timer disabled and the owner gone,
    // the session stays until a takeover; an ICMP port unreachable for the owner's port is
    // counted in icmp_unreach (Table M-6), logged once per event (A1.7), and does not end it.
    use g7250_radio::session::{CnC, Event, Session};
    const OWNER: ([u8; 4], u16) = ([10, 0, 0, 5], 50_000);
    const OTHER: ([u8; 4], u16) = ([10, 0, 0, 6], 50_000);
    let general = |reg_port: u16| {
        let mut p = vec![0u8; 60];
        p[31..33].copy_from_slice(&reg_port.to_be_bytes());
        p // byte 38 = 0: the hardware timer disabled
    };
    let mut hp = vec![0u8; 1444];
    hp[4] = 1;
    let mut s = Server::new();
    let mut session = Session::new();
    let texts = |s: &Server| -> Vec<String> {
        let (a, b) = s.log.0.range();
        (a..b).filter_map(|q| s.log.0.entry(q)).map(|e| String::from_utf8(e.text().to_vec()).unwrap()).collect()
    };
    // No session: nothing is the owner's port.
    assert!(!s.port_unreachable(&session, OWNER, 1));
    assert_eq!(s.stats.icmp_unreach, 0);
    assert!(texts(&s).is_empty());
    session.on_cnc(OWNER, CnC::General, &general(7000), 10, true);
    let started = session.on_cnc(OWNER, CnC::HighPriority, &hp, 11, true);
    assert!(matches!(started.as_slice(), [Event::Started { owner: OWNER, .. }]));
    // The owner's source port, then its register destination: each counted and logged once.
    assert!(s.port_unreachable(&session, OWNER, 20));
    assert_eq!(s.stats.icmp_unreach, 1);
    assert!(s.port_unreachable(&session, (OWNER.0, 7000), 21));
    assert_eq!(s.stats.icmp_unreach, 2);
    let log = texts(&s);
    assert_eq!(log.len(), 2, "{log:?}");
    assert_eq!(log[0], "ICMP port unreachable for the owner's port 10.0.0.5:50000; session kept");
    assert_eq!(log[1], "ICMP port unreachable for the owner's port 10.0.0.5:7000; session kept");
    // Another host's port, or another port of the owner's host: neither counted nor logged.
    assert!(!s.port_unreachable(&session, OTHER, 22));
    assert!(!s.port_unreachable(&session, (OWNER.0, 50_001), 23));
    assert_eq!(s.stats.icmp_unreach, 2);
    assert_eq!(texts(&s).len(), 2);
    // The session stays: with the timer disabled, an hour without C&C ends nothing.
    assert_eq!(session.owner(), Some(OWNER));
    assert_eq!(session.tick(3_600_000, false, true), None);
    assert_eq!(session.owner(), Some(OWNER));
    // GET_STATS reports the count.
    let got: Vec<(Vec<u8>, u64)> = s.stats.table_m6().iter().map(|&(n, v)| (n.to_vec(), v)).collect();
    assert!(got.contains(&(b"icmp_unreach".to_vec(), 2)), "{got:?}");
}

#[test]
fn once_the_build_holds_s2_and_t3_c3_tags_9_and_10_are_answered_and_written_up_to_them_0074_t_a3_03() {
    // 0094 (b), 0074: with the build's P-PWR-2 (the emulator keying build: S2 3.0, T3 70 degC),
    // GET_CONFIG answers tags 9 and 10 (the build's values where none is stored); SET_CONFIG
    // stores them up to the build's values and refuses a looser one with 49.
    let Some((s2, t3)) = g7250_radio::calset::build_s2_t3() else { return };
    use g7250_proto::mgmt::payload::Config;
    let enc = |c: &Config| {
        let mut b = [0u8; 256];
        let n = c.encode(&mut b).unwrap();
        b[..n].to_vec()
    };
    let mut s = Server::new();
    let mut w = World::new();
    w.secret = Some([7; 32]);
    w.config = enc(&Config::factory());
    let _ = s.take_effects();
    let p = w.call(&mut s, HOST, &req(5, Command::GetConfig, &[]), 0).unwrap().2;
    let c = Config::decode(&p).unwrap();
    assert_eq!((c.swr_s2_x100, c.pa_temp_t3), (Some((s2 / 10) as u16), Some((t3 / 100) as u16)), "the build's values");
    let (s2_x100, t3_dc) = ((s2 / 10) as u16, (t3 / 100) as u16);
    for (i, (c, want)) in [
        (Config { swr_s2_x100: Some(s2_x100 + 1), ..Default::default() }, Status::NotAllowed),
        (Config { pa_temp_t3: Some(t3_dc + 1), ..Default::default() }, Status::NotAllowed),
        (Config { swr_s2_x100: Some(s2_x100), pa_temp_t3: Some(t3_dc), ..Default::default() }, Status::Ok),
        (Config { swr_s2_x100: Some(250), pa_temp_t3: Some(650), ..Default::default() }, Status::Ok),
        // Below SWR 1.0 (spec 7e4b018c): 48; 1.0 itself stored.
        (Config { swr_s2_x100: Some(99), ..Default::default() }, Status::InvalidConfig),
        (Config { swr_s2_x100: Some(0), ..Default::default() }, Status::InvalidConfig),
        (Config { swr_s2_x100: Some(100), ..Default::default() }, Status::Ok),
    ]
    .iter()
    .enumerate()
    {
        assert_eq!(authed(&mut w, &mut s, HOST, 10 + 10 * i as u32, Command::SetConfig, &enc(c), 100 * i as u64).0, *want, "{c:?}");
        let fx = s.take_effects();
        assert_eq!(fx.is_empty(), *want != Status::Ok, "{fx:?}");
    }
}

/// emu's T-B10-55 run on 1c2f46b2: with every pass busy (a DUC stream on 1029, DDC0 first) the
/// management requests from 31.59 to 45.00 s were never read and no load line came. A busy pass
/// goes on to the loop's tail (the stats, the load line, socket 7251) once every BUSY_TAIL_MS, so
/// a request waits at most that long plus a pass, and the load line keeps its 10 s period.
#[test]
fn a_busy_pass_goes_on_to_the_management_socket_and_the_load_line_every_10_ms() {
    use g7250_radio::mgmt::{busy_tail_due, load_report_due, BUSY_TAIL_MS};
    assert_eq!(BUSY_TAIL_MS, 10);
    assert!(busy_tail_due(None, 0), "the first busy pass at once");
    assert!(!busy_tail_due(Some(100), 109));
    assert!(busy_tail_due(Some(100), 110));
    // 15 s of busy passes every 0.5 ms: a tail every 10 ms, the load line every 10 s in them.
    let (mut last, mut tails, mut load, mut lines) = (None, 0u32, Some(0u64), 0u32);
    let mut gap_max = 0u64;
    let mut prev = 0u64;
    for t in (0..15_000_000u64).step_by(500).map(|us| us / 1000) {
        if busy_tail_due(last, t) {
            last = Some(t);
            tails += 1;
            gap_max = gap_max.max(t - prev);
            prev = t;
            if load_report_due(load, t, true) {
                load = Some(t);
                lines += 1;
            }
        }
    }
    assert_eq!(tails, 1500);
    assert!(gap_max <= BUSY_TAIL_MS);
    assert_eq!(lines, 1);
}

/// emu's prove55 run on 1c2f46b2: busy_pass_max_us 53393 that no step maximum explained. The net
/// loop sums each step's time within a pass; a pass over 10 ms that is the longest so far gives one
/// console line with its parts, the steps that ran more than once with their count, and the time
/// no step covers.
#[test]
fn a_long_pass_gives_one_console_line_per_new_maximum_with_its_parts() {
    use g7250_radio::mgmt::{LongPass, PassKind, LONG_PASS_US, STEPS, STEP_CATCHUP, STEP_DUC_HANDLE, STEP_SLOT, STEP_STATUS_KEYED, STEP_TICK_KEY, STEP_TICK_LIMITS};
    assert_eq!((LONG_PASS_US, STEPS, STEP_SLOT, STEP_CATCHUP, STEP_TICK_KEY, STEP_TICK_LIMITS, STEP_DUC_HANDLE, STEP_STATUS_KEYED), (10_000, 19, 13, 14, 15, 16, 17, 18));
    let mut l = LongPass::new();
    // 10 ms is not over the threshold: no line.
    l.begin();
    l.add(0, 9_000);
    assert_eq!(l.end(PassKind::Busy, 10_000), None);
    // A keyed busy pass: the tick, six slots, twenty DUC I&Q datagrams, one catch-up part.
    l.begin();
    l.add(0, 1_900);
    for _ in 0..6 {
        l.add(STEP_SLOT, 3_200);
    }
    for _ in 0..20 {
        l.add(5, 900);
    }
    l.add(STEP_CATCHUP, 300);
    let line = l.end(PassKind::Busy, 53_393).expect("over 10 ms, the first");
    assert_eq!(line.other_us, 53_393 - 1_900 - 6 * 3_200 - 20 * 900 - 300);
    assert_eq!(
        format!("net: {line}"),
        "net: long pass busy 53393 us: tick=1900 duc_iq=18000x20 slot=19200x6 catchup=300 other=13993"
    );
    // A shorter long pass after it: no line (one per new maximum); a longer one: a line.
    l.begin();
    l.add(8, 30_000);
    assert_eq!(l.end(PassKind::Tail, 40_000), None);
    l.begin();
    l.add(7, 60_000);
    let line = l.end(PassKind::General, 61_000).expect("a new maximum");
    assert_eq!(format!("{line}"), "long pass general 61000 us: disc=60000 other=1000");
    // Parts over the total (a step that straddles a pass end) leave other at 0, never negative.
    l.begin();
    l.add(0, 90_000);
    assert_eq!(l.end(PassKind::Busy, 80_000).map(|x| x.other_us), Some(0));
    // An index past the steps is ignored.
    l.begin();
    l.add(STEPS, 1);
    // The longest line fits the console well: every step with u64::MAX and a count.
    let mut l = LongPass::new();
    for i in 0..STEPS {
        l.add(i, u64::MAX / 32);
        l.add(i, u64::MAX / 32);
    }
    let line = l.end(PassKind::Busy, u64::MAX).unwrap();
    assert!(format!("net: {line}").len() < 700);
}

#[test]
fn the_steps_risen_since_the_last_load_line_are_printed_before_a_restart_bounded() {
    // emu on T-A1-94 (3683aa56): an 8.1 s step before a restart never reached a load line.
    use g7250_radio::mgmt::{RISEN_MAX, RISEN_MIN_US, RisenSteps, STEPS};
    let printed = [100u64; STEPS];
    // Nothing rose by 10 ms: no line.
    let mut now = printed;
    now[3] += RISEN_MIN_US - 1;
    assert!(RisenSteps { now: &now, printed: &printed, wdg_gap_max_ms: 1_900 }.line().is_none());
    // One step rose: only it, then the IWDG's longest gap (openg7250, emu: the gap over a step
    // that ends in a restart).
    now[12] = 8_118_000;
    let l = format!("{}", RisenSteps { now: &now, printed: &printed, wdg_gap_max_ms: 281 }.line().unwrap());
    assert_eq!(l, "steps risen since the last load line: step_mghandle_us=8118000 wdg_gap_max_ms=281");
    // Every step rose: RISEN_MAX names, then the rest counted; the line stays short.
    let all = [9_999_999_999u64; STEPS]; // 10 digits: up to 2.7 h a step
    let l = format!("{}", RisenSteps { now: &all, printed: &printed, wdg_gap_max_ms: 9_999_999_999 }.line().unwrap());
    assert_eq!(l.matches('=').count(), RISEN_MAX + 1);
    assert!(l.ends_with(&format!(" +{} more wdg_gap_max_ms=9999999999", STEPS - RISEN_MAX)), "{l}");
    // At most 270 bytes with the net prefix and the line end: about 24 ms at 115200 baud (10 bits
    // a byte); the console ring holds 2048.
    assert!(l.len() + "net: ".len() + 2 <= 270, "{} bytes", l.len());
    // A wrap-safe printed value never panics.
    assert!(RisenSteps { now: &printed, printed: &[u64::MAX; STEPS], wdg_gap_max_ms: 0 }.line().is_none());
}

/// Keyed 48's P4-c: busy_net_us_ps is the net task's busy share of the window between two rolls,
/// scaled to a second, never above 1 000 000 (emu's 4a77bf73 run read 2 252 767: a whole stretch
/// without a sleep went into the second it ended in).
#[test]
fn busy_per_s_is_the_windows_share_of_a_second_and_never_above_one_p4_c() {
    use g7250_radio::mgmt::busy_per_s;
    assert_eq!(busy_per_s(500_000, 1_000_000), 500_000);
    assert_eq!(busy_per_s(1_050_000, 1_050_000), 1_000_000, "a window a pass long over 1 s, all busy");
    assert_eq!(busy_per_s(475_000, 950_000), 500_000, "a short window: its share");
    assert_eq!(busy_per_s(2_252_767, 1_000_000), 1_000_000, "never above the window");
    assert_eq!(busy_per_s(0, 1_000_000), 0);
    assert_eq!(busy_per_s(1_200_000, 0), 1_000_000, "the first roll: no window known, the sum capped");
    assert_eq!(busy_per_s(300, 0), 300);
    assert!(busy_per_s(u32::MAX, u32::MAX) <= 1_000_000, "no overflow, a stalled roll's window reads low");
    assert_eq!(busy_per_s(999_000, 999_000), 1_000_000, "a window under 1 s all busy: the whole second");
    assert_eq!(busy_per_s(300, 999), 300, "a window under 1 ms: the sum");
    for w in [500_000u32, 999_000, 1_000_000, 1_001_000, 1_060_000, 4_000_000] {
        for b in [0u32, 1, 1_000, 333_333, w / 2, w] {
            let exact = (b as u64 * 1_000_000 / w as u64).min(1_000_000) as i64;
            assert!((busy_per_s(b, w) as i64 - exact).abs() <= 1 + exact / 1000, "{b} of {w}: {} against {exact}", busy_per_s(b, w));
        }
    }
}

/// 0152 (a), emu's count on 660a2a4e: keyed beside a DUC stream the net task formats the load line
/// in parts of LOAD_PART_FIELDS fields with a check of 1027 and 1029 between them (net.rs
/// load_line), into one buffer of LOAD_LINE_MAX bytes written whole. The parts in turn are the
/// line of one println!, byte for byte, for every part size, at the line's longest too.
#[test]
fn the_load_line_in_parts_is_the_same_bytes_as_the_whole_line_0152_a() {
    use g7250_radio::mgmt::{LOAD_FIELDS, LOAD_LINE_MAX, LOAD_NAMES, LOAD_PART_FIELDS, LOAD_TAIL_NAMES, LoadReport, PASSES, PASS_NAMES, STEPS, STEP_NAMES, Stats};
    assert_eq!(LOAD_FIELDS, STEP_NAMES.len() + LOAD_NAMES.len() + PASS_NAMES.len() + LOAD_TAIL_NAMES.len());
    assert_eq!((STEPS, PASSES), (STEP_NAMES.len(), PASS_NAMES.len()));
    let mut st = Stats::default();
    for (k, v) in st.steps.iter_mut().enumerate() {
        *v = 1000 + k as u64;
    }
    for (k, v) in st.wakes_per_s.iter_mut().enumerate() {
        *v = 2000 + k as u64;
    }
    for (k, v) in st.busy_us_per_s.iter_mut().enumerate() {
        *v = 3000 + k as u64;
    }
    for (k, v) in st.pass_per_s.iter_mut().enumerate() {
        *v = 4000 + k as u64;
    }
    (st.hp_gap_max_us, st.hp_gap_duc_max_us, st.chip_long_polls, st.spi_dma_stuck, st.limits_gap_max_us) = (5001, 5002, 5003, 5004, 5005);
    let parts = |st: &Stats, n: usize| {
        let mut line = String::from("net: ");
        let mut from = 0;
        while from < LOAD_FIELDS {
            LoadReport(st).write_part(&mut line, from, from + n).unwrap();
            from += n;
        }
        line
    };
    let whole = format!("net: {}", LoadReport(&st));
    for n in 1..=LOAD_FIELDS + 1 {
        assert_eq!(parts(&st, n), whole, "parts of {n}");
    }
    // Each field once, in the order of the names, its own value.
    let mut at = 0;
    let values = st.steps.iter().chain(&st.wakes_per_s).chain(&st.busy_us_per_s).chain(&st.pass_per_s).copied().chain([5001, 5002, 5003, 5004, 5005]);
    for (n, v) in STEP_NAMES.iter().chain(LOAD_NAMES.iter()).chain(PASS_NAMES.iter()).chain(LOAD_TAIL_NAMES.iter()).zip(values) {
        let f = format!(" {}={v}", String::from_utf8_lossy(n));
        let i = whole[at..].find(&f).unwrap_or_else(|| panic!("{f} after {at} in {whole}"));
        at += i + f.len();
    }
    assert_eq!(at, whole.len(), "nothing after the last field");
    // A part past the end writes nothing; part 0 alone starts with "load".
    let mut empty = String::new();
    LoadReport(&st).write_part(&mut empty, LOAD_FIELDS, LOAD_FIELDS + 5).unwrap();
    assert!(empty.is_empty());
    let mut first = String::new();
    LoadReport(&st).write_part(&mut first, 0, 1).unwrap();
    assert_eq!(first, "load step_tick_us=1000");
    // At the line's longest, the board's part size into a buffer of LOAD_LINE_MAX bytes, as the
    // board's heapless::String: the whole line fits, no part is cut.
    let max = Stats { steps: [u64::MAX; STEPS], wakes_per_s: [u64::MAX; g7250_radio::mgmt::LOADS], busy_us_per_s: [u64::MAX; g7250_radio::mgmt::LOADS], pass_per_s: [u64::MAX; PASSES], hp_gap_max_us: u64::MAX, hp_gap_duc_max_us: u64::MAX, chip_long_polls: u64::MAX, spi_dma_stuck: u64::MAX, limits_gap_max_us: u64::MAX, ..Stats::default() };
    let line = parts(&max, LOAD_PART_FIELDS);
    assert_eq!(line, format!("net: {}", LoadReport(&max)));
    assert!(line.len() <= LOAD_LINE_MAX, "{} bytes", line.len());
    // A part of the board's size at its longest is a fraction of the line (about a sixth).
    assert!(LOAD_FIELDS.div_ceil(LOAD_PART_FIELDS) >= 5, "{} parts", LOAD_FIELDS.div_ceil(LOAD_PART_FIELDS));
}
