//! A1.9 "Commanded reset": UPDATE_ACTIVATE and ROLLBACK are commanded resets as RESTART and FACTORY_RESET are; with RF
//! still present they wait for RF gone (at most t_reset_wait = 2 s from the receipt where the radio was not keyed) and
//! are refused with 59 in P-RF-3's threshold mode when it does not go (T-A1-36). No network.

use std::net::{Ipv4Addr, SocketAddrV4};

use g7250_refmodel::codes::mgmt::st;
use g7250_refmodel::codes::mgmt::{FACTORY_RESET, GET_CHALLENGE as CHALLENGE, ROLLBACK, SET_CONFIG, SET_FIRST_SECRET as FIRST};
use g7250_refmodel::codes::port;
use g7250_refmodel::crypto::hmac_sha256;
use g7250_refmodel::radio::{Config, Image, Radio, Rx, Tx, S};

const SECRET: [u8; 32] = [7; 32];

struct Host {
    r: Radio,
    t: u64,
    id: u32,
}

impl Host {
    fn new() -> Host {
        let mut h = Host { r: Radio::new(Config::default(), 0), t: S, id: 1 };
        assert_eq!(h.raw(FIRST, &SECRET, None).unwrap().0, st::OK);
        h
    }
    fn raw(&mut self, cmd: u16, p: &[u8], auth: Option<&[u8]>) -> Option<(u16, Vec<u8>)> {
        self.id += 1;
        let mut d = 0x4737_4D47u32.to_be_bytes().to_vec();
        d.extend_from_slice(&[1, 0, 1, auth.is_some() as u8]);
        d.extend_from_slice(&self.id.to_be_bytes());
        d.extend_from_slice(&cmd.to_be_bytes());
        d.extend_from_slice(&[0, 0]);
        d.extend_from_slice(&(p.len() as u16).to_be_bytes());
        d.extend_from_slice(p);
        if let Some(c) = auth {
            let mut m = c.to_vec();
            m.extend_from_slice(&d);
            d.extend_from_slice(&hmac_sha256(&SECRET, &m));
        }
        self.t += S / 10;
        let src = SocketAddrV4::new(Ipv4Addr::new(127, 0, 0, 1), 40_000);
        let out = self.r.on_datagram(self.t, &Rx { src, local_port: port::MGMT, to_ip: None, data: &d });
        reply(&out)
    }
    fn req(&mut self, cmd: u16, p: &[u8]) -> Option<(u16, Vec<u8>)> {
        let c = self.raw(CHALLENGE, &[], None).expect("challenge").1;
        self.raw(cmd, p, Some(&c))
    }
    /// The other slot holds an image that checks good (ROLLBACK can be accepted, 0064).
    fn other_good(&mut self) {
        let o = (self.r.fw.other() - 1) as usize;
        self.r.fw.slots[o] = Some(Image { version: (1, 0, 1), len: 1024, sha: [0; 32], good: true, integ: 1, corrupt: false });
    }
    /// RF present after an unkey now: forward power at fwd_mw, threshold mode with P_rf_off 1 W.
    fn rf_lingering(&mut self, fwd_mw: u32) {
        self.r.cfg.build_prf3 = Some((0, 1_000));
        self.r.sensors.fwd_mw = fwd_mw;
        self.r.rf.unkey_at = Some(self.t);
    }
}

fn reply(out: &[Tx]) -> Option<(u16, Vec<u8>)> {
    out.iter().find(|t| t.src_port == port::MGMT).map(|t| (u16::from_be_bytes([t.data[14], t.data[15]]), t.data[18..].to_vec()))
}

#[test]
fn rollback_with_rf_held_waits_and_is_refused_with_59_at_t_reset_wait() {
    let mut h = Host::new();
    h.other_good();
    let running = h.r.fw.running;
    h.rf_lingering(5_000);
    assert_eq!(h.req(ROLLBACK, &[]), None, "no reply while RF is present");
    let t0 = h.t;
    assert_eq!(reply(&h.r.tick(t0 + 1_900_000)), None, "still waiting before t_reset_wait");
    let out = h.r.tick(t0 + 2_050_000);
    assert_eq!(reply(&out).map(|r| r.0), Some(st::RF_NOT_GONE), "59 at t_reset_wait");
    assert_eq!(h.r.fw.running, running, "no reset: the running slot unchanged");
}

#[test]
fn rollback_with_rf_going_replies_0_then_resets() {
    let mut h = Host::new();
    h.other_good();
    let running = h.r.fw.running;
    h.rf_lingering(5_000);
    assert_eq!(h.req(ROLLBACK, &[]), None, "no reply while RF is present");
    h.r.sensors.fwd_mw = 0; // RF gone
    let t0 = h.t;
    let out = h.r.tick(t0 + 100_000);
    assert_eq!(reply(&out).map(|r| r.0), Some(st::OK), "the reply once RF is gone");
    assert_ne!(h.r.fw.running, running, "then the rollback's reset");
}

#[test]
fn a_power_loss_while_a_factory_reset_waits_for_rf_gone_leaves_the_old_values_a1_6a() {
    let mut h = Host::new();
    let addr = h.r.addr;
    let resets = h.r.resets;
    h.rf_lingering(5_000);
    assert_eq!(h.req(FACTORY_RESET, &[]), None, "no reply while RF is present: the reset has not started");
    assert!(h.r.mgmt().secret.is_some(), "before the reset starts: the secret still set");
    h.r.reset("power-on", None); // a power loss inside t_reset_wait
    let after_power = h.r.resets;
    h.r.sensors.fwd_mw = 0; // RF gone after the start
    h.r.rf.unkey_at = None;
    let t0 = h.t;
    for k in 1..=30 {
        let out = h.r.tick(t0 + k * 100_000);
        assert_eq!(reply(&out), None, "no reply to the request the power loss ended");
    }
    assert_eq!(h.r.resets, after_power, "no reset after the start: the factory reset never ran");
    assert!(h.r.resets > resets);
    assert!(h.r.mgmt().secret.is_some(), "the secret kept: Table A1-4 as before");
    assert_eq!(h.r.addr, addr);
    assert_eq!(h.req(FACTORY_RESET, &[]).map(|r| r.0), Some(st::OK), "the secret still works (a new request: 0)");
}

#[test]
fn a_power_loss_while_an_address_change_waits_for_rf_gone_leaves_the_old_address_a1_6a() {
    let mut h = Host::new();
    let addr = h.r.addr;
    h.rf_lingering(5_000);
    let mut conf = vec![1, 1, 1];
    for (tag, v) in [(2u8, [10, 9, 8, 7]), (3, [255, 255, 0, 0]), (4, [10, 9, 0, 1])] {
        conf.extend_from_slice(&[tag, 4]);
        conf.extend_from_slice(&v);
    }
    assert_eq!(h.req(SET_CONFIG, &conf).map(|r| r.0), Some(st::OK), "the address change answered");
    assert_eq!(h.r.addr, addr, "with RF present the address waits for RF gone");
    h.r.reset("power-on", None);
    h.r.sensors.fwd_mw = 0;
    h.r.rf.unkey_at = None;
    let t0 = h.t;
    for k in 1..=10 {
        h.r.tick(t0 + k * 100_000);
    }
    assert_eq!(h.r.addr, addr, "the power loss before RF gone: the old address, not applied after the start");
}
