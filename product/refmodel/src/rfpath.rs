//! The RF path of A3.1b, A3.9 and A3.9a (model extension b): relay states, the key sequence (T/R relay, settle,
//! SEND, RF delay, RF) and the unkey sequence (RF off, RF gone, SEND released, T/R back, deferred changes).
//!
//! PLACEHOLDERS: `t_settle` 20 ms (the value the spec names for the model, T-A3-56), `t_rf_off` 30 ms and `P_rf_off`
//! 1 W are simulated (P-RF-2, P-RF-3); each `tx_band` entry is its own relay state (P-RF-1's placeholder). None is
//! measured and none comes from the HIS. A pass on the model is no radio result.
//!
//! RF gone: `t_rf_off` after the unkey and forward power (the safety core's reading) at or below `P_rf_off`; at
//! `t_reset_wait` (2 s) with RF still present, the fault state with RF_NOT_KEYED (A3.9a item 1a).
//!
//! GPL-3.0-or-later, (c) 2026 ON8ST.

pub const T_SETTLE_US: u64 = 20_000;
pub const T_RF_OFF_US: u64 = 30_000;
pub const P_RF_OFF_MW: u32 = 1_000;
pub const T_RESET_WAIT_US: u64 = 2_000_000;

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
    pub pending: Option<Pending>,
    /// rf.log (model only): (t_us, kind, value)
    pub log: Option<Vec<(u64, &'static str, u32)>>,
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

    pub fn settled(&self, t: u64) -> bool {
        t >= self.last_cmd + T_SETTLE_US
    }

    /// The bound of the wait (A3.9a item 3): `t_rf_off` + `t_settle` from the edge, for the relays to have settled.
    pub fn past_bound(&self, p: &Pending, t: u64) -> bool {
        p.send_at.is_none() && t > p.edge + T_RF_OFF_US + T_SETTLE_US
    }
}
