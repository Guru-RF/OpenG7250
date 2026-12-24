// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! `STREAM_STATUS` (Table B8-2): one byte per stream, bit 7 running, [6:0] reason (Table B8-3
//! "Stream reason"): 0 none or running; 1 not enabled by the host; 2 not offered by this
//! firmware; 3 sample rate not offered; 4 sample size not offered; 5 data format not offered
//! (General byte 39); 6 time stamp or VITA-49 requested; 8 link below 100 Mbit/s; 9 run bit
//! clear; 11 VNA mode requested; 13 frequency encoding mismatch; 14 TX not calibrated.

use crate::session::{Ddc, General};

pub const RUNNING: u8 = 0x80;

/// What DDC0 depends on.
#[derive(Clone, Copy, Debug)]
pub struct DdcInputs {
    pub link_ok: bool,
    pub running: bool,
    pub general: Option<General>,
    pub ddc: Option<Ddc>,
    /// The offered rates, as record `ddc_rates` (B4.8: bit 0 48, bit 1 96, bit 2 192, bit 3
    /// 384): 384 only with P-NET-1, and only the rates P-RX-2 has a frame for (0060 point 2.4).
    pub rates: u8,
    /// DDC0 I&Q is built in this firmware (step 4). Until then a valid set-up reports reason 2.
    pub ddc0_built: bool,
    /// A firmware update is in progress (reason 10, A1.8).
    pub update: bool,
    /// Keyed beside a DUC I&Q stream: from the first step of the key sequence to the unkey, while
    /// the owner's DUC I&Q feeds the DUC (SSB, AM, FM from port 1029; not keyed CW or the tune
    /// carrier, which discard the host's I&Q; B10.7 "DDC0 beside a DUC stream", 0142, spec
    /// ad70470b).
    pub keyed_beside_duc: bool,
    /// Record `ddc0_keyed_max`, ksps (B4.8; ddc::DDC0_KEYED_MAX_KSPS).
    pub keyed_max_ksps: u32,
    /// A new DDC0 set-up waits for the safe state of A3.6 to have its frame written (reason 16;
    /// B6.1; 0144): ddc::Ddc0::waits_for_safe_state.
    pub setup_waits: bool,
    /// DDC0 waits keyed beside a DUC stream with the DUC FIFO below the slot's 5 ms margin, for a
    /// DDC0 packet period or more (reason 17; B10.7 item 1; 0148 (c)): ddc::MarginWait.
    pub duc_margin_wait: bool,
}

/// DDC0 reason 15: paused while keyed beside a DUC stream at a rate above record
/// `ddc0_keyed_max` (Table B8-3; B10.7 "DDC0 beside a DUC stream" item 1; 0142). A planned pause:
/// DDC0 runs on in the radio and its numbers skip by the packets not sent (ddc::Ddc0).
pub const KEYED_PAUSE: u8 = 15;

/// DDC0 reason 16: a new set-up (a rate or a frequency, or the first frame) waits for the safe
/// state of A3.6, because a configuration frame is written only then (B6.1; Table B8-3; 0144):
/// from the first pass that holds it until its frame is written. No DDC0 packet goes meanwhile;
/// at the frame write the stream goes on at the new set-up, skipping at least one number
/// without byte 30 bit [0] (B11.7; ddc::Ddc0::frame_written).
pub const SETUP_WAITS: u8 = 16;

/// DDC0 reason 17: "I&Q not far enough ahead" (Table B8-3; B10.7 "DDC0 beside a DUC stream" item
/// 1; decision 0148 (c), spec 2f746330 and 06f58d88): keyed beside a DUC stream at or below
/// `ddc0_keyed_max`, the DUC FIFO below the 5 ms margin 0145 (c)'s slot needs, for one DDC0 packet
/// period. A planned pause as reason 15's (ddc::Ddc0): the reader stops, the numbers skip at its
/// end, no byte 30 bit [0], neither rx_lost nor rx_late. Ends when the FIFO holds the margin
/// again, at the unkey, or at the DUC stream's end (ddc::MarginWait).
pub const DUC_MARGIN_WAIT: u8 = 17;

/// Byte 39 values read as the offered format (Big-Endian, 3-byte): 0x00, and only bit [0]
/// and/or bit [2] set (B6.3; Annex X2, C9).
pub fn format_offered(b39: u8) -> bool {
    b39 & !0b101 == 0
}

pub fn rate_offered(ksps: u16, rates: u8) -> bool {
    let bit = match ksps {
        48 => 0,
        96 => 1,
        192 => 2,
        384 => 3,
        _ => return false,
    };
    rates & (1 << bit) != 0
}

/// The radio-wide reasons, first in the order of Table B8-3 (0042 addendum, as 0110
/// orders them): 10 update in progress, 8 link below 100 Mbit/s, 9 run bit clear. So on a slow
/// link every stream byte reads 8 (10 during an update), whatever the run bit: the answer of
/// B5.8 to a run bit or a `CAP_REQUEST` says why no stream starts.
fn radio_wide(update: bool, running: bool, link_ok: bool) -> Option<u8> {
    if update {
        Some(10)
    } else if !link_ok {
        Some(8)
    } else if !running {
        Some(9)
    } else {
        None
    }
}

/// DDC0 byte of `STREAM_STATUS`, in the order of Table B8-3 (spec/draft 2469917; 0110; 0142;
/// 0144; 0148): 10, 8, 9; 1; 13, 6, 11, 12, 5; 2, 14; 15, 17, 16; 3, 4, 7.
pub fn ddc0(i: &DdcInputs) -> u8 {
    if let Some(r) = radio_wide(i.update, i.running, i.link_ok) {
        return r;
    }
    // B5.2: without a DDC-specific packet DDC0 counts as not enabled.
    let Some(d) = i.ddc else { return 1 };
    if !d.enable {
        return 1;
    }
    if let Some(g) = i.general {
        if !g.phase_word {
            return 13; // discovery byte 21 is 1: phase words (B3.8)
        }
        if g.timestamp || g.vita {
            return 6;
        }
        if g.vna {
            return 11;
        }
        if !format_offered(g.format) {
            return 5;
        }
    }
    // Before P-RX-2 a DDC0 enable gets reason 2, whatever the rate and size (B6.1; 0042).
    if !i.ddc0_built {
        return 2;
    }
    // 15 after 2 and 14 (14 applies to DUC0 only), before the stream parameters (0142).
    if i.keyed_beside_duc && u32::from(d.rate_ksps) > i.keyed_max_ksps {
        return KEYED_PAUSE;
    }
    // 17 after 15 and before 16 (0148 (c)).
    if i.keyed_beside_duc && i.duc_margin_wait {
        return DUC_MARGIN_WAIT;
    }
    // 16 right after 15 (0144). It applies only to a set-up DDC0 can run with (an offered rate
    // and sample size; ddc::asked), so it never stands in for 3 or 4.
    if i.setup_waits {
        return SETUP_WAITS;
    }
    if !rate_offered(d.rate_ksps, i.rates) {
        return 3;
    }
    if !(d.size == 24 || d.size == 0) {
        return 4;
    }
    RUNNING
}

/// What DUC0 depends on.
#[derive(Clone, Copy, Debug)]
pub struct DucInputs {
    pub update: bool,
    pub running: bool,
    pub link_ok: bool,
    /// The session's General packet, if any: byte 37 bit [3] (13).
    pub general: Option<General>,
    /// DUC-specific byte 5 bit [0] EER as in force (12; Table B10-2: "EER not offered").
    pub eer: bool,
    /// Record `tx` bit 1 (2: TX not implemented; B10, 0039).
    pub tx_implemented: bool,
    /// Record `tx` bit 4 (14: TX not calibrated; A1.12, 0039).
    pub tx_calibrated: bool,
    /// DUC-specific bytes 14-15 honoured, rate 192 (3: sample rate not offered; B10.6).
    pub rate_ok: bool,
    /// DUC-specific byte 16 honoured, 24 bits (4: sample size not offered; B10.6).
    pub bits_ok: bool,
}

/// DUC0 byte of `STREAM_STATUS`, in the order of Table B8-3: 10, 8, 9 (radio-wide; 0110); 13
/// frequency encoding mismatch (General byte 37 bit [3], B3.8); 12 EER requested (DUC-specific
/// byte 5 bit [0]); 2 TX not implemented; 14 TX not calibrated. [P2] has no host enable for
/// DUC0, so 1 does not apply; the other General refusals (6, 11, 5) concern the DDC data.
pub fn duc0(i: &DucInputs) -> u8 {
    if let Some(r) = radio_wide(i.update, i.running, i.link_ok) {
        return r;
    }
    if i.general.is_some_and(|g| !g.phase_word) {
        return 13;
    }
    if i.eer {
        return 12;
    }
    if !i.tx_implemented {
        return 2;
    }
    if !i.tx_calibrated {
        return 14;
    }
    // The stream parameters last (Table B8-3, the same order for every stream byte; spec
    // 1e52198): rate, then size.
    if !i.rate_ok {
        return 3;
    }
    if !i.bits_ok {
        return 4;
    }
    // Nothing refuses: running (Table B8-2, bit 7; reason 0), as the other stream bytes.
    RUNNING
}

/// Whether General bytes 24-28 ask for the fixed wideband parameters (B6.10; Annex X1 D14):
/// each byte 0 or the fixed value (512 samples, 16 bits, 50 ms, 8 packets per frame); zero in
/// byte 26 is the [P2] default 16, the same value.
pub fn wb_params_offered(p: [u8; 5]) -> bool {
    let spp = u16::from_be_bytes([p[0], p[1]]);
    matches!(spp, 0 | 512) && matches!(p[2], 0 | 16) && matches!(p[3], 0 | 50) && matches!(p[4], 0 | 8)
}

/// What the wideband stream depends on (B6.10).
#[derive(Clone, Copy, Debug)]
pub struct WbInputs {
    pub link_ok: bool,
    pub running: bool,
    pub update: bool,
    pub general: Option<General>,
    /// Wideband is offered: record `streams` bit 4 (B4.8).
    pub offered: bool,
}

/// Wideband byte of `STREAM_STATUS` (Table B8-3 order): 10, 8, 9 (0110); 1 not enabled (General byte 23
/// bit [0], or no General packet); 2 not offered; 7 parameters not offered.
pub fn wideband(i: &WbInputs) -> u8 {
    if let Some(r) = radio_wide(i.update, i.running, i.link_ok) {
        return r;
    }
    let Some(g) = i.general.filter(|g| g.wb_enable) else { return 1 };
    if !i.offered {
        return 2;
    }
    if !wb_params_offered(g.wb_params) {
        return 7;
    }
    RUNNING
}

/// Microphone byte: not offered in this version (B6.11; 0031), so never running. The radio-wide
/// reasons come first, then 2 not offered (Table B8-3 order). [P2] has no host enable for the
/// microphone stream, so reason 1 never applies; nor do the General-packet refusals, which
/// concern the DDC data.
pub fn microphone(update: bool, running: bool, link_ok: bool) -> u8 {
    radio_wide(update, running, link_ok).unwrap_or(2)
}

/// The whole register: [7:0] DDC0, [15:8] DUC0, [23:16] microphone, [31:24] wideband.
pub const fn register(ddc0: u8, duc0: u8, mic: u8, wideband: u8) -> u32 {
    ddc0 as u32 | ((duc0 as u32) << 8) | ((mic as u32) << 16) | ((wideband as u32) << 24)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok() -> DdcInputs {
        DdcInputs {
            link_ok: true,
            running: true,
            general: Some(General { phase_word: true, ..Default::default() }),
            ddc: Some(Ddc { enable: true, rate_ksps: 192, size: 24 }),
            rates: 0x07,
            ddc0_built: true,
            update: false,
            keyed_beside_duc: false,
            keyed_max_ksps: 0,
            setup_waits: false,
            duc_margin_wait: false,
        }
    }

    #[test]
    fn reason_17_waiting_for_the_duc_margin_after_15_and_before_16_in_table_b8_3_order_0148() {
        let mut i = ok();
        i.keyed_max_ksps = 192;
        i.duc_margin_wait = true;
        assert_eq!(ddc0(&i), RUNNING, "only keyed beside a DUC stream");
        i.keyed_beside_duc = true;
        assert_eq!(DUC_MARGIN_WAIT, 17);
        assert_eq!(ddc0(&i), DUC_MARGIN_WAIT);
        i.setup_waits = true;
        assert_eq!(ddc0(&i), DUC_MARGIN_WAIT, "17 before 16");
        i.keyed_max_ksps = 96;
        assert_eq!(ddc0(&i), KEYED_PAUSE, "15 before 17");
        i.keyed_max_ksps = 192;
        i.ddc0_built = false;
        assert_eq!(ddc0(&i), 2, "2 before 17");
    }

    #[test]
    fn reason_16_a_set_up_waiting_for_the_safe_state_right_after_15_in_table_b8_3_order_0144() {
        let mut i = ok();
        i.setup_waits = true;
        assert_eq!(SETUP_WAITS, 16);
        assert_eq!(ddc0(&i), SETUP_WAITS);
        i.keyed_beside_duc = true;
        assert_eq!(ddc0(&i), KEYED_PAUSE, "15 before 16");
        i.keyed_beside_duc = false;
        i.ddc0_built = false;
        assert_eq!(ddc0(&i), 2, "2 before 16");
        i.ddc0_built = true;
        i.running = false;
        assert_eq!(ddc0(&i), 9, "the radio-wide reasons before 16");
        i.running = true;
        i.ddc = Some(Ddc { enable: false, rate_ksps: 192, size: 24 });
        assert_eq!(ddc0(&i), 1, "1 before 16");
        i.ddc = Some(Ddc { enable: true, rate_ksps: 192, size: 24 });
        i.setup_waits = false;
        assert_eq!(ddc0(&i), RUNNING);
    }

    #[test]
    fn reason_15_keyed_beside_a_duc_stream_above_ddc0_keyed_max_in_table_b8_3_order_0142() {
        let mut i = ok();
        i.keyed_beside_duc = true;
        assert_eq!(ddc0(&i), KEYED_PAUSE, "192 above a max of 0");
        i.keyed_max_ksps = 48;
        assert_eq!(ddc0(&i), KEYED_PAUSE, "192 above 48");
        i.ddc = Some(Ddc { enable: true, rate_ksps: 48, size: 24 });
        assert_eq!(ddc0(&i), RUNNING, "48 runs at a max of 48");
        i.keyed_max_ksps = 0;
        assert_eq!(ddc0(&i), KEYED_PAUSE, "every rate pauses at a max of 0");
        // Order: 10, 8, 9, 1, 13, 6, 11, 5, 2 before 15; 15 before 3, 4.
        i.ddc0_built = false;
        assert_eq!(ddc0(&i), 2);
        i.ddc0_built = true;
        i.ddc = Some(Ddc { enable: true, rate_ksps: 384, size: 24 });
        assert_eq!(ddc0(&i), KEYED_PAUSE, "15 before 3");
        i.ddc = Some(Ddc { enable: true, rate_ksps: 192, size: 16 });
        assert_eq!(ddc0(&i), KEYED_PAUSE, "15 before 4");
        i.general = Some(General { phase_word: true, format: 0x02, ..Default::default() });
        assert_eq!(ddc0(&i), 5, "5 before 15");
        let mut i = ok();
        i.keyed_beside_duc = true;
        i.ddc = Some(Ddc { enable: false, rate_ksps: 192, size: 24 });
        assert_eq!(ddc0(&i), 1, "1 before 15");
        i.ddc = Some(Ddc { enable: true, rate_ksps: 192, size: 24 });
        i.running = false;
        assert_eq!(ddc0(&i), 9, "9 before 15");
        // Not keyed beside a DUC stream: DDC0 runs at its rate.
        i.running = true;
        i.keyed_beside_duc = false;
        assert_eq!(ddc0(&i), RUNNING);
    }

    #[test]
    fn reasons() {
        assert_eq!(ddc0(&ok()), RUNNING);
        let mut i = ok();
        i.ddc = Some(Ddc { enable: true, rate_ksps: 384, size: 24 });
        assert_eq!(ddc0(&i), 3); // 384 not offered until P-NET-1
        i.ddc = Some(Ddc { enable: true, rate_ksps: 768, size: 24 });
        assert_eq!(ddc0(&i), 3);
        // A rate P-RX-2 has no frame for is not offered (0060 point 2.4): 96 missing.
        i.rates = 0b101;
        i.ddc = Some(Ddc { enable: true, rate_ksps: 96, size: 24 });
        assert_eq!(ddc0(&i), 3);
        i.ddc = Some(Ddc { enable: true, rate_ksps: 48, size: 24 });
        assert_eq!(ddc0(&i), RUNNING);
        i.rates = 0x07;
        i.ddc = Some(Ddc { enable: true, rate_ksps: 192, size: 16 });
        assert_eq!(ddc0(&i), 4);
        i.ddc = Some(Ddc { enable: true, rate_ksps: 192, size: 0 });
        assert_eq!(ddc0(&i), RUNNING);
        let mut i = ok();
        i.general = Some(General { phase_word: true, format: 0x02, ..Default::default() }); // little-endian
        assert_eq!(ddc0(&i), 5);
        i.general = Some(General { phase_word: true, format: 0x05, ..Default::default() });
        assert_eq!(ddc0(&i), RUNNING);
        // B6.6-c: VITA-49 (byte 37 bit 1) alone refuses with 6, as the timestamp bit does.
        i.general = Some(General { phase_word: true, vita: true, format: 0x05, ..Default::default() });
        assert_eq!(ddc0(&i), 6, "VITA-49 alone: 6");
        i.general = Some(General { phase_word: true, timestamp: true, format: 0x05, ..Default::default() });
        assert_eq!(ddc0(&i), 6, "timestamp alone: 6");
        let mut i = ok();
        i.ddc = None;
        assert_eq!(ddc0(&i), 1);
        i.link_ok = false;
        assert_eq!(ddc0(&i), 8);
        // 8 before 9, 10 before both (Table B8-3 order, 0042 addendum; 0110): on a slow
        // link the byte reads 8 whatever the run bit.
        i.running = false;
        assert_eq!(ddc0(&i), 8, "slow link, run bit clear: 8");
        i.link_ok = true;
        assert_eq!(ddc0(&i), 9, "run bit clear on a fast link: 9");
        i.link_ok = false;
        i.update = true;
        assert_eq!(ddc0(&i), 10);
        // 1 comes before the General-packet refusals.
        let mut i = ok();
        i.ddc = Some(Ddc { enable: false, rate_ksps: 192, size: 24 });
        i.general = Some(General { phase_word: true, format: 0x02, ..Default::default() });
        assert_eq!(ddc0(&i), 1);
        // Order among the General refusals: 13, 6, 11, 5.
        i.ddc = Some(Ddc { enable: true, rate_ksps: 192, size: 24 });
        i.general = Some(General { phase_word: false, timestamp: true, vna: true, format: 0x02, ..Default::default() });
        assert_eq!(ddc0(&i), 13);
        i.general = Some(General { phase_word: true, timestamp: true, vna: true, format: 0x02, ..Default::default() });
        assert_eq!(ddc0(&i), 6);
        i.general = Some(General { phase_word: true, vna: true, format: 0x02, ..Default::default() });
        assert_eq!(ddc0(&i), 11);
        let mut i = ok();
        i.ddc0_built = false;
        assert_eq!(ddc0(&i), 2);
        // Not offered beats rate and size (T-B6-27); the General checks still come first.
        i.ddc = Some(Ddc { enable: true, rate_ksps: 768, size: 16 });
        assert_eq!(ddc0(&i), 2);
        i.general = Some(General { phase_word: true, format: 0x02, ..Default::default() });
        assert_eq!(ddc0(&i), 5);
        assert_eq!(register(9, 14, 9, 9), 0x0909_0E09);
    }

    #[test]
    fn duc0_reasons_in_table_b8_3_order() {
        let ok = DucInputs {
            update: false,
            running: true,
            link_ok: true,
            general: Some(General { phase_word: true, ..Default::default() }),
            eer: false,
            tx_implemented: true,
            tx_calibrated: true,
            rate_ok: true,
            bits_ok: true,
        };
        assert_eq!(duc0(&ok), RUNNING, "nothing refuses: running, bit 7 (Table B8-2)");
        assert_eq!(duc0(&DucInputs { tx_calibrated: false, ..ok }), 14);
        assert_eq!(duc0(&DucInputs { tx_implemented: false, tx_calibrated: false, ..ok }), 2, "2 before 14");
        assert_eq!(duc0(&DucInputs { eer: true, tx_implemented: false, ..ok }), 12, "12 before 2");
        let mismatch = Some(General { phase_word: false, ..Default::default() });
        assert_eq!(duc0(&DucInputs { general: mismatch, eer: true, ..ok }), 13, "13 before 12");
        // No General packet yet: no mismatch to report.
        assert_eq!(duc0(&DucInputs { general: None, tx_calibrated: false, ..ok }), 14);
        // The other General refusals are DDC's, not DUC0's.
        let ddc_only = Some(General { phase_word: true, timestamp: true, vna: true, format: 0x02, ..Default::default() });
        assert_eq!(duc0(&DucInputs { general: ddc_only, ..ok }), RUNNING);
        // The radio-wide reasons come first: 10, then 8, then 9 (0110).
        // 3 (rate) and 4 (bits) after 2 and 14, rate before bits (spec 1e52198; T-B10-10).
        assert_eq!(duc0(&DucInputs { rate_ok: false, ..ok }), 3);
        assert_eq!(duc0(&DucInputs { bits_ok: false, ..ok }), 4);
        assert_eq!(duc0(&DucInputs { rate_ok: false, bits_ok: false, ..ok }), 3, "3 before 4");
        assert_eq!(duc0(&DucInputs { tx_calibrated: false, rate_ok: false, bits_ok: false, ..ok }), 14, "14 before 3 and 4");
        assert_eq!(duc0(&DucInputs { tx_implemented: false, tx_calibrated: false, rate_ok: false, ..ok }), 2, "2 before 3");
        assert_eq!(duc0(&DucInputs { eer: true, rate_ok: false, bits_ok: false, ..ok }), 12, "12 before 3 and 4");
        let all = DucInputs { general: mismatch, eer: true, tx_implemented: false, tx_calibrated: false, rate_ok: false, bits_ok: false, ..ok };
        assert_eq!(duc0(&DucInputs { link_ok: false, ..all }), 8);
        assert_eq!(duc0(&DucInputs { running: false, link_ok: false, ..all }), 8, "slow link, run bit clear: 8 (0110)");
        assert_eq!(duc0(&DucInputs { running: false, ..all }), 9, "run bit clear on a fast link: 9");
        assert_eq!(duc0(&DucInputs { update: true, running: false, link_ok: false, ..all }), 10);
    }

    #[test]
    fn on_a_slow_link_every_stream_byte_reads_8_whatever_the_run_bit_0110() {
        // 0110 (Table B8-3 radio-wide order 10, 8, 9; B5.8; T-B5-12): the answer to a
        // run bit or a CAP_REQUEST before any run bit says why no stream starts.
        for update in [false, true] {
            for running in [false, true] {
                for link_ok in [false, true] {
                    let want = if update {
                        Some(10)
                    } else if !link_ok {
                        Some(8)
                    } else if !running {
                        Some(9)
                    } else {
                        None
                    };
                    assert_eq!(radio_wide(update, running, link_ok), want, "update {update} running {running} link {link_ok}");
                    assert_eq!(microphone(update, running, link_ok), want.unwrap_or(2));
                }
            }
        }
        // Every stream byte, before any run bit, on a slow link.
        let mut d = ok();
        d.running = false;
        d.link_ok = false;
        assert_eq!(ddc0(&d), 8);
    }

    #[test]
    fn microphone_never_runs() {
        // B6.11: not offered; the radio-wide reasons first (Table B8-3: 10, 8, 9, then 2; 0110).
        assert_eq!(microphone(false, true, true), 2);
        assert_eq!(microphone(false, true, false), 8);
        assert_eq!(microphone(false, false, false), 8, "slow link, run bit clear: 8 (0110)");
        assert_eq!(microphone(false, false, true), 9, "run bit clear on a fast link: 9");
        assert_eq!(microphone(true, false, false), 10);
        assert_eq!(microphone(true, true, true), 10);
        for b in 0..8u8 {
            let m = microphone(b & 1 != 0, b & 2 != 0, b & 4 != 0);
            assert_eq!(m & RUNNING, 0);
            assert_eq!((register(0, 0, m, 0) >> 16) as u8, m);
        }
    }

    #[test]
    fn wideband_reasons_and_parameters() {
        let g = |enable: bool, p: [u8; 5]| Some(General { wb_enable: enable, wb_params: p, ..Default::default() });
        let ok = WbInputs { link_ok: true, running: true, update: false, general: g(true, [0; 5]), offered: true };
        assert_eq!(wideband(&ok), RUNNING, "zeros read as the fixed values");
        assert_eq!(wideband(&WbInputs { general: g(true, [0x02, 0x00, 16, 50, 8]), ..ok }), RUNNING);
        assert_eq!(wideband(&WbInputs { general: g(true, [0x02, 0x00, 0, 0, 0]), ..ok }), RUNNING);
        for p in [[0x01, 0x00, 0, 0, 0], [0, 0, 8, 0, 0], [0, 0, 0, 20, 0], [0, 0, 0, 0, 32], [0x02, 0x01, 0, 0, 0]] {
            assert_eq!(wideband(&WbInputs { general: g(true, p), ..ok }), 7, "{p:?}");
        }
        // Not enabled beats not offered beats the parameters (Table B8-3: 1, then 2, then 7).
        assert_eq!(wideband(&WbInputs { general: g(false, [9; 5]), offered: false, ..ok }), 1);
        assert_eq!(wideband(&WbInputs { general: None, ..ok }), 1);
        assert_eq!(wideband(&WbInputs { general: g(true, [9; 5]), offered: false, ..ok }), 2);
        assert_eq!(wideband(&WbInputs { running: false, ..ok }), 9);
        assert_eq!(wideband(&WbInputs { link_ok: false, ..ok }), 8);
        assert_eq!(wideband(&WbInputs { update: true, running: false, ..ok }), 10);
    }
}
