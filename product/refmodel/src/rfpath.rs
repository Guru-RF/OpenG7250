//! The RF path of A3.1b, A3.9 and A3.9a (model extension b): relay states, the key sequence (T/R relay, settle,
//! SEND, RF delay, RF) and the unkey sequence (RF off, RF gone, SEND released, T/R back, deferred changes).
//!
//! PLACEHOLDERS: `t_settle` 20 ms (the value the spec names for the model, T-A3-56), `t_rf_off` 30 ms and `P_rf_off`
//! 1 W are simulated (P-RF-2, P-RF-3); each `tx_band` entry is its own relay state (P-RF-1's placeholder). None is
//! measured and none comes from the HIS. A pass on the model is no radio result.
//!
//! RF gone: the spec takes the forward power below `P_rf_off` or the guard time `t_rf_off`, whichever the hardware
//! design uses; the model asks for both (stricter): `t_rf_off` after the unkey and forward power (the safety core's
//! reading) below `P_rf_off`. At `t_reset_wait` (2 s) with RF still present, the fault state with RF_NOT_KEYED
//! (A3.9a item 1a).
//!
//! At the unkey SEND is released in one write and the relays move in a later one (spec 8686ac46): SEND is the rear
//! SEND contact's transmit control (P-SYS-8), the model's own line ("send"), apart from the T/R relay and the band relays.
//!
//! The sequence of a key (A3.9a items 3, 4): the wait (RF gone; the band relays to the TX state and settled, while
//! unkeyed; bounded by `t_rf_off` + `t_settle` from the edge), then the key (T/R relay and RX attenuator to TX:
//! TX_STATE bit 0 and the TX time from here, A3.4d), the T/R settle, SEND, the RF delay, RF.
//!
//! MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.

pub const T_SETTLE_US: u64 = 20_000;
/// 0153 (a): the firmware's own step from RF gone to the relay command, part of A3.9a item 3's bound
pub const T_STEP_US: u64 = 1_000;
pub const T_RF_OFF_US: u64 = 30_000;
pub const P_RF_OFF_MW: u32 = 1_000;
pub const T_RESET_WAIT_US: u64 = 2_000_000;
/// A write after SEND's release (spec 8686ac46: the relays in a later write): this long after it, in the same tick, so
/// the bound of A3.9a item 3 keeps its time (a whole tick later cost T-A3-76 about one key in ten on rgate)
pub const WRITE_GAP_US: u64 = 10;

/// The relay state a frequency needs: the index (1-based) of its `tx_band` entry, 0 for a receive frequency in no
/// entry (P-RF-1's placeholder: each entry its own state; outside them the widest receive segment).
pub fn state_of(hz: u32, bands: &[(u32, u32)]) -> u16 {
    bands.iter().position(|(lo, hi)| hz >= *lo && hz <= *hi).map_or(0, |i| i as u16 + 1)
}

/// A key request waiting for the RF path (A3.9a item 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pending {
    pub source: u8,
    /// arrival of the 0->1 edge
    pub edge: u64,
    /// the TX state it keys in
    pub target: u16,
    /// the key: T/R moved to TX after the band relays settled (A3.9a items 3, 4); TX_STATE bit 0 from here
    pub key_at: Option<u64>,
    /// SEND asserted at; RF follows after the RF delay
    pub send_at: Option<u64>,
}

#[derive(Debug, Clone, Default)]
pub struct RfPath {
    /// the relay state in force
    pub state: u16,
    pub tr_tx: bool,
    pub send: bool,
    /// the last relay command (settle counts from it)
    pub last_cmd: u64,
    /// the unkey whose RF is still going
    pub unkey_at: Option<u64>,
    /// SEND released at (this tick): the return to receive (T/R, the relays, the deferred attenuators) and a waiting
    /// key's relays come in a later write, WRITE_GAP_US after it, and no other relay change comes in this tick
    /// (spec 8686ac46, A3.9a: SEND released, the relays in a later write)
    pub release_at: Option<u64>,
    pub pending: Option<Pending>,
    /// rf.log (model only): (t_us, kind, value)
    pub log: Option<Vec<(u64, &'static str, u32)>>,
    /// --t-rf-off-ms: the RF-gone guard time (0: T_RF_OFF_US); the bound of item 3 follows it
    pub t_rf_off_us: u64,
    /// --relays settle: a relay still moving is not commanded again before it settles (P-RF-2's second half);
    /// an edge during the return to the receive state waits for it, then for the TX state (A3.9a items 3, 3a)
    pub settle_first: bool,
}

impl RfPath {
    pub fn note(&mut self, t: u64, kind: &'static str, v: u32) {
        if let Some(l) = self.log.as_mut() {
            if l.len() < 100_000 {
                l.push((t, kind, v));
            }
        }
    }

    /// Command the relays to `state` (no-op where in force).
    pub fn relays(&mut self, t: u64, state: u16) {
        if self.state != state {
            self.state = state;
            self.last_cmd = t;
            self.note(t, "relay", state as u32);
        }
    }

    pub fn tr(&mut self, t: u64, tx: bool) {
        if self.tr_tx != tx {
            self.tr_tx = tx;
            self.last_cmd = t;
            self.note(t, "tr", tx as u32);
        }
    }

    pub fn set_send(&mut self, t: u64, on: bool) {
        if self.send != on {
            self.send = on;
            self.note(t, "send", on as u32);
        }
    }

    pub fn t_rf_off(&self) -> u64 {
        if self.t_rf_off_us == 0 { T_RF_OFF_US } else { self.t_rf_off_us }
    }

    pub fn settled(&self, t: u64) -> bool {
        t >= self.last_cmd + T_SETTLE_US
    }

    /// The bound of the wait (A3.9a item 3): `t_rf_off` + `t_step` + `t_settle` from the edge (0153 (a)), for the band
    /// relays to have settled before the key.
    pub fn past_bound(&self, p: &Pending, t: u64) -> bool {
        p.key_at.is_none() && t > p.edge + self.t_rf_off() + T_STEP_US + T_SETTLE_US
    }
}
