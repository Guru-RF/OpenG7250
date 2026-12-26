// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! Capability record, version 1.2 (spec B4.8, Table B4-1; 0003, 0020 §26, 0142), 208 registers from
//! `CAP_BASE` = 0x0000. Values are constant for a session (B4.7).

/// Registers in the record (`cap_length`, version 1.2; 0142).
pub const LEN: usize = 0xD0;

/// The 50 MHz maximum power P50, 0.1 W: the build's P-PWR-2 (its maximum power at 50 MHz, bytes
/// 56 to 59, mW; 0079), from a value that decodes; 0 while the build holds none (a release: 0 W until P-PWR-2 is set by a
/// spec change, 0079, 0128). The emulator keying build holds the simulated 90 W.
const P50: u16 = p50_of(crate::calset::values::BUILD_P_PWR_2);

/// P50 in 0.1 W of a build's P-PWR-2: only from a value that decodes as a whole
/// (PPwr2::decode, const; fw-m2's N1 on a7fec969), as the other rows of the build's P-PWR-2; one
/// that does not, or none, leaves 50 MHz at 0 W.
const fn p50_of(v: Option<&[u8]>) -> u16 {
    match v {
        Some(v) => match crate::calset::PPwr2::decode(v) {
            Ok(p) => {
                let mw = p.max_50mhz_mw / 100;
                if mw > u16::MAX as u32 { u16::MAX } else { mw as u16 }
            }
            Err(_) => 0,
        },
        None => 0,
    }
}
/// The 50 MHz entry's AM field (0087 (a)): the AM carrier limit there, 25 W, or P50 / 4 if that
/// is lower, so 100 % modulation stays within P50 PEP (90 W: 22.5 W); 0 with P50 at 0.
const AM50: u16 = if P50 / 4 < 250 { P50 / 4 } else { 250 };

/// Transmit ranges of region 0 (Table A3-0), in Hz, with the maximum powers in 0.1 W
/// (SSB/CW/FM, AM). Range 10 (50 MHz): P50 of the build's P-PWR-2 and its AM field (0079,
/// 0087), 0 while P-PWR-2 is pending.
pub const TX_BANDS: [(u32, u32, u16, u16); 10] = [
    (1_800_000, 2_000_000, 1000, 250),
    (3_500_000, 3_900_000, 1000, 250),
    (7_000_000, 7_200_000, 1000, 250),
    (10_100_000, 10_150_000, 1000, 250),
    (14_000_000, 14_350_000, 1000, 250),
    (18_068_000, 18_168_000, 1000, 250),
    (21_000_000, 21_450_000, 1000, 250),
    (24_890_000, 24_990_000, 1000, 250),
    (28_000_000, 29_700_000, 1000, 250),
    (50_000_000, 54_000_000, P50, AM50),
];

/// What the record needs from the build and the radio.
#[derive(Clone, Copy, Debug)]
pub struct Params {
    /// [31:24] major, [23:16] minor, [15:0] build.
    pub fw_version: u32,
    /// Record `tx` bit 1: TX implemented in this firmware (B4.8; B10).
    pub tx_implemented: bool,
    /// Record `tx` bit 4: the calibration set is complete (A1.12); always 0 while bit 1 is 0.
    pub tx_calibrated: bool,
    /// 384 ksps offered (only once the SPI link to the CH394 is shown fast enough, P-NET-1).
    pub rate_384: bool,
    /// DDC0 offered: the FPGA bus gate is open and the calibration set holds P-RX-2 (B6.1;
    /// 0042; 0060): the `ddc_rates` bits of the rates P-RX-2 has a frame for; `None` if not.
    pub rx_rates: Option<u8>,
}

/// Wideband in the record (B4.8; B6.10): `streams` bit 4, `wb_format` (512 samples, 16 bits,
/// 50 ms) and `wb_frame` (8 packets per frame) while offered; 0 while not.
pub fn apply_wb(r: &mut [u32; LEN], offered: bool) {
    r[0x0C] = (r[0x0C] & !(1 << 4)) | ((offered as u32) << 4);
    r[0x55] = if offered { 0x0200_1032 } else { 0 };
    r[0x56] = if offered { 8 } else { 0 };
}

/// `streams` bit 0 and `ddc_rates` for the DDC0 state (B4.8; 0042; 0060 point 2.4): while
/// DDC0 is not offered `ddc_rates` keeps the rates of this firmware; once it is, only those
/// P-RX-2 has a frame for.
pub fn apply_rx(r: &mut [u32; LEN], rate_384: bool, rx_rates: Option<u8>) {
    let fw: u32 = if rate_384 { 0x0F } else { 0x07 };
    r[0x0C] = (r[0x0C] & !1) | rx_rates.is_some() as u32;
    r[0x10] = match rx_rates {
        Some(m) => fw & m as u32,
        None => fw,
    };
}

const fn ascii4(s: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*s)
}

/// The forward-power limit of each `tx_band` entry, mW, for the drive cap at the key (0085;
/// fw review M1): the lower of the band's built-in maximum and its C-3 limit (Table M-3
/// tag 8, 0.1 W) in `config`, the Table M-3 items as GET_CONFIG gives them (C-3 lost: 0 W). A
/// configuration that does not decode gives 0 on every band, the safe side.
pub fn band_limits_mw(config: &[u8]) -> [u32; TX_BANDS.len()] {
    let c3 = g7250_proto::mgmt::payload::Config::decode(config).ok();
    core::array::from_fn(|i| match &c3 {
        Some(c) => {
            let builtin = TX_BANDS[i].2 as u32 * 100;
            c.band_limit[i].map_or(builtin, |v| builtin.min(v as u32 * 100))
        }
        None => 0,
    })
}

/// The persistent maximum continuous TX time, ms (C-3 tag 7; A1.6, A3.4 rule 1): the stored
/// value, never above the built-in [`crate::regmap::BUILTIN_TX_TIME_MS`]; the built-in value
/// without one (also while C-3 is lost: "the other C-3 items take their built-in values"). A
/// configuration that does not decode gives 0, the safe side, as [`band_limits_mw`] does.
pub fn max_tx_time_ms(config: &[u8]) -> u32 {
    let builtin = crate::regmap::BUILTIN_TX_TIME_MS;
    match g7250_proto::mgmt::payload::Config::decode(config) {
        Ok(c) => c.max_tx_time_ms.map_or(builtin, |v| v.min(builtin)),
        Err(_) => 0,
    }
}

/// C-3 tags 9 (S2 × 100) and 10 (T3, 0.1 °C) of the stored configuration (A1.6), for the
/// persistent S2 and T3 (regmap set_persistent_s2_t3); none for a configuration that does not
/// decode (its bands are closed at 0 W anyway, band_limits_mw).
pub fn c3_s2_t3(config: &[u8]) -> (Option<u16>, Option<u16>) {
    g7250_proto::mgmt::payload::Config::decode(config).map_or((None, None), |c| (c.swr_s2_x100, c.pa_temp_t3))
}

/// Record `tx` bit 4 (B4.8; A1.12 item 3): 1 exactly when TX is implemented and calibrated from
/// the stored set and the build (M4 step 1). Written when the set changes, which only happens with
/// no session running (57) and TX disarmed (50), so the record of the next session carries it
/// (B4.7). Bits 0-3 stay as built.
pub fn apply_tx(r: &mut [u32; LEN], implemented: bool, calibrated: bool) {
    let cal = implemented && calibrated;
    r[0x20] = (r[0x20] & !(1 << 4)) | ((cal as u32) << 4);
}

/// The record fields of P-SEN-1 (B4.8; 0095): from the stored set's valid P-SEN-1, or
/// the built-in values without one (N 4095, one constant set, no constants; coupler not
/// reported). Written when the set changes; the record of the next session carries them
/// (A1.12 item 3).
pub fn apply_sen(r: &mut [u32; LEN], cal: Option<&crate::calset::RecordCal>) {
    match cal {
        Some(c) => {
            r[0x57] = c.cal_info;
            r[0x58] = c.cal_supply_c;
            for (i, set) in c.cal_power.iter().enumerate() {
                r[0x59 + 6 * i..0x59 + 6 * i + 6].copy_from_slice(set);
            }
            r[0xBB] = c.coupler;
        }
        None => {
            r[0x57] = (4095 << 16) | (1 << 8);
            r[0x58] = 0;
            r[0x59..0x59 + 96].fill(0);
            r[0xBB] = 0;
        }
    }
}

pub fn build(p: &Params) -> [u32; LEN] {
    let mut r = [0u32; LEN];
    r[0x00] = ascii4(b"G725"); // cap_magic
    r[0x01] = 0x0001_0002; // cap_version 1.2 (0142)
    r[0x02] = LEN as u32; // cap_length
    r[0x03] = 0x0001_0000; // regmap_version 1.0
    r[0x04] = ascii4(b"G725"); // product_name "G7250-P2"
    r[0x05] = ascii4(b"0-P2");
    r[0x08] = p.fw_version;
    r[0x09] = 44; // p2_version
    r[0x0A] = 0; // hw_revision: not identified (HIS-18)
    r[0x0B] = 0x01 | (1 << 4); // level 1 present; active level 1
    // RX IQ only once P-RX-2 is set (0042); TX IQ per tx bit 1; no audio, mic, wideband.
    r[0x0C] = (p.tx_implemented as u32) << 1;
    r[0x0D] = 1; // num_adc
    r[0x0E] = 1; // num_ddc (0004)
    r[0x0F] = 1; // num_duc
    apply_rx(&mut r, p.rate_384, p.rx_rates); // streams bit 0, ddc_rates
    r[0x11] = 0x00C0_0018; // duc_format: 192 ksps, 24 bits
    r[0x12] = 122_880_000; // dsp_clock_hz (B3.8)
    r[0x13] = 2; // rx_range_count
    r[0x14] = 500_000;
    r[0x15] = 30_000_000;
    r[0x16] = 50_000_000;
    r[0x17] = 54_000_000;
    // Two antenna connectors; bit 8 (host can select, ANT_SELECT, 0099) once P-ANT-1 is set; no
    // RX-only input.
    r[0x1C] = 2 | ((crate::regmap::P_ANT_1.is_some() as u32) << 8);
    r[0x1D] = 0b0_1111; // atu: present, host-controlled (0032), per-band memory, external tuner present; bit 4 0 (P-SYS-8)
    r[0x1E] = (20 << 16) | 150; // atu_range
    r[0x1F] = 0b110_1111; // telemetry: fwd, rev, PA temp, supply V, PA current, ADC overload; no separate supply current
    let tx_cal = p.tx_implemented && p.tx_calibrated;
    r[0x20] = 1 | ((p.tx_implemented as u32) << 1) | (1 << 2) | (1 << 3) | ((tx_cal as u32) << 4);
    r[0x21] = TX_BANDS.len() as u32;
    for (i, (lo, hi, pmax, pam)) in TX_BANDS.iter().enumerate() {
        r[0x22 + 3 * i] = *lo;
        r[0x23 + 3 * i] = *hi;
        r[0x24 + 3 * i] = ((*pmax as u32) << 16) | *pam as u32;
    }
    r[0x52] = (7251 << 16) | 1; // mgmt
    // regmap_groups: 0-5 present; 6 (front end, 0101) once P-RF-4 is set; 7 not in this version.
    r[0x53] = 0b11_1111 | ((crate::frontend::P_RF_4.is_some() as u32) << 6);
    r[0x54] = 100; // link: minimum 100 Mbit/s
    // wb_format, wb_frame: 0 (no wideband before M2).
    r[0x57] = (4095 << 16) | (1 << 8); // cal_info: N = 4095, one constant set, no constants yet (P-SEN-1)
    // cal_supply_c, cal_power: 0 until calibrated.
    r[0xB9] = crate::telemetry::STATUS_FILL; // status_fill: the fields status_packet fills (Table B9-1)
    r[0xBA] = 0; // clock_ref: no reference PLL known (HIS-05)
    r[0xBB] = 0; // coupler: not reported (P-SEN-1)
    r[0xBC] = (1000 << 16) | (10 << 8) | 1; // tlm_rates
    r[0xBD] = (50 << 16) | 1; // status_rates
    // tlm_count and tlm_desc[0..7]: one descriptor per present telemetry register (B4.8;
    // telemetry::tlm_desc; T-B9-06).
    let (n, d) = crate::telemetry::tlm_desc();
    r[0xBE] = n;
    r[0xBF..=0xCE].copy_from_slice(&d);
    // ddc0_keyed_max (0142; B10.7 "DDC0 beside a DUC stream").
    r[0xCF] = crate::ddc::DDC0_KEYED_MAX_KSPS;
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn telemetry_antennas_and_regmap_groups_are_table_b4_1s_b4_8() {
        // B4.8 rows 0x1C, 0x1F and 0x53 (PLAN 22: values set, never asserted until now).
        let r = build(&Params { fw_version: 0, tx_implemented: true, tx_calibrated: false, rate_384: false, rx_rates: None });
        // telemetry: bits 0, 1, 2, 3, 5 for the ADC1 inputs of HIS 85, bit 4 = 0 (no separate
        // supply-current input), bit 6 = 1 (ADC peak, HIS 80).
        assert_eq!(r[0x1F], 1 << 0 | 1 << 1 | 1 << 2 | 1 << 3 | 1 << 5 | 1 << 6);
        assert_eq!(r[0x1F] >> 4 & 1, 0);
        // antennas: 2 connectors; bit 8 once P-ANT-1 is set (0099); bit 9 no RX-only input.
        assert_eq!(r[0x1C] & 0xFF, 2);
        assert_eq!(r[0x1C] >> 8 & 1, crate::regmap::P_ANT_1.is_some() as u32);
        assert_eq!(r[0x1C] >> 9, 0);
        // regmap_groups: groups 0-5 present (2 the TX and safety group this firmware has; 3, 4,
        // 5 with their values pending hardware); 6 only once P-RF-4 is set; 7 = 0 (P-SYS-8).
        assert_eq!(r[0x53] & 0b11_1111, 0b11_1111);
        assert_eq!(r[0x53] >> 6 & 1, crate::frontend::P_RF_4.is_some() as u32);
        assert_eq!(r[0x53] >> 7, 0);
    }

    #[test]
    fn the_persistent_max_tx_time_is_c3_tag_7_never_above_the_built_in_value() {
        use g7250_proto::mgmt::payload::Config;
        let enc = |c: &Config| {
            let mut b = [0u8; g7250_proto::mgmt::payload::MAX_CONFIG];
            let n = c.encode(&mut b).unwrap();
            b[..n].to_vec()
        };
        let mut c = Config::factory();
        assert_eq!(max_tx_time_ms(&enc(&c)), crate::regmap::BUILTIN_TX_TIME_MS, "the factory value");
        c.max_tx_time_ms = Some(60_000);
        assert_eq!(max_tx_time_ms(&enc(&c)), 60_000);
        c.max_tx_time_ms = Some(400_000);
        assert_eq!(max_tx_time_ms(&enc(&c)), crate::regmap::BUILTIN_TX_TIME_MS, "never above the built-in value");
        c.max_tx_time_ms = None;
        assert_eq!(max_tx_time_ms(&enc(&c)), crate::regmap::BUILTIN_TX_TIME_MS, "none stored: the built-in value");
        assert_eq!(max_tx_time_ms(&[0xFF, 0xFF, 0xFF]), 0, "does not decode: the safe side");
    }

    #[test]
    fn record_tx_bit_4_follows_the_calibration_and_needs_bit_1_m4_step_1() {
        let mut r = build(&Params { fw_version: 0, tx_implemented: true, tx_calibrated: false, rate_384: false, rx_rates: None });
        assert_eq!(r[0x20], 0b0_1111);
        apply_tx(&mut r, true, true);
        assert_eq!(r[0x20], 0b1_1111, "bits 0-3 as built, bit 4 set");
        apply_tx(&mut r, true, false);
        assert_eq!(r[0x20], 0b0_1111);
        apply_tx(&mut r, false, true);
        assert_eq!(r[0x20] >> 4 & 1, 0, "never with bit 1 clear (0039)");
    }

    #[test]
    fn the_record_ranges_are_the_ranges_the_key_path_checks() {
        let r: std::vec::Vec<(u32, u32)> = TX_BANDS.iter().map(|b| (b.0, b.1)).collect();
        assert_eq!(r.as_slice(), &g7250_safety::keypath::TX_RANGES);
    }

    fn rec() -> [u32; LEN] {
        build(&Params { fw_version: 0x0001_0007, tx_implemented: false, tx_calibrated: false, rate_384: false, rx_rates: None })
    }

    #[test]
    fn header_and_identity() {
        let r = rec();
        assert_eq!(r[0], 0x4737_3235);
        assert_eq!(r[1], 0x0001_0002);
        assert_eq!(r[2], 0xD0);
        assert_eq!(&r[4..8], &[0x4737_3235, 0x302D_5032, 0, 0]);
        assert_eq!(r[9], 44);
        assert_eq!(r[0x0E], 1);
        assert_eq!(r[0x12], 122_880_000);
        assert_eq!(r[0x52], 0x1C53_0001);
        assert_eq!(r[0x54], 100);
        // DDC0 not offered before P-RX-2 (T-B6-27).
        assert_eq!(r[0x0C] & 1, 0);
        assert_eq!(r[0x10], 0x07);
        let mut r = build(&Params { fw_version: 0, tx_implemented: false, tx_calibrated: false, rate_384: false, rx_rates: Some(0b1001) });
        assert_eq!(r[0x0C] & 1, 1);
        // Only the rates with a P-RX-2 frame, and 384 only with P-NET-1 (0060 point 2.4).
        assert_eq!(r[0x10], 0b0001);
        apply_rx(&mut r, true, Some(0b1001));
        assert_eq!(r[0x10], 0b1001);
        apply_rx(&mut r, false, None);
        assert_eq!((r[0x0C] & 1, r[0x10]), (0, 0x07));
    }

    #[test]
    fn the_fixed_record_fields_have_the_values_of_b4_8_and_their_unused_bits_are_0_b4_10() {
        // Values from B4.8's table (spec/draft 142a943), not from build().
        let r = build(&Params { fw_version: 0x0102_0003, tx_implemented: false, tx_calibrated: false, rate_384: false, rx_rates: None });
        assert_eq!(r[0x03], 0x0001_0000, "regmap_version 1.0");
        assert_eq!(r[0x08], 0x0102_0003, "fw_version as built");
        assert_eq!(r[0x0B], 0x11, "level: level 1 present and active; no level 2 before G6");
        assert_eq!(r[0x0F], 1, "num_duc");
        assert_eq!(r[0x11], 0x00C0_0018, "duc_format: 192 ksps, 24 bits");
        assert_eq!(r[0x13], 2, "rx_range_count");
        assert_eq!(&r[0x14..0x18], &[500_000, 30_000_000, 50_000_000, 54_000_000], "rx_range 0.5-30 MHz, 50-54 MHz (B6.8)");
        assert_eq!(&r[0x18..0x1C], &[0; 4], "rx_range 3 and 4 unused: 0 (B4.10)");
        assert_eq!(r[0x1D], 0b0_1111, "atu: bits 0-3; bit 4 0 in this version");
        assert_eq!(r[0x1E], (20 << 16) | 150, "atu_range 20-150 ohm");
        assert_eq!(r[0x1F], 0b110_1111, "telemetry: bits 0, 1, 2, 3, 5, 6; bit 4 0");
        assert_eq!(r[0xBC], (1000 << 16) | (10 << 8) | 1, "tlm_rates 1000, 10, 1");
        // Bits B4.8 does not define are 0 (B4.10).
        assert_eq!(r[0x0B] & !0xF7, 0, "level bits 3 and 8-31");
        assert_eq!(r[0x1D] & !0x1F, 0, "atu bits 5-31");
        assert_eq!(r[0x1F] & !0x7F, 0, "telemetry bits 7-31");
        assert_eq!(r[0x11] & 0xFF00, 0, "duc_format bits 8-15");
        assert_eq!(&r[0x06..0x08], &[0, 0], "product_name's unused tail");
    }

    #[test]
    fn wideband_fields_follow_the_offer() {
        let mut r = rec();
        assert_eq!((r[0x0C] & 0x10, r[0x55], r[0x56]), (0, 0, 0), "not offered: bit 4 and both fields 0");
        apply_wb(&mut r, true);
        assert_eq!((r[0x0C] & 0x10, r[0x55], r[0x56]), (0x10, 0x0200_1032, 8));
        assert_eq!(r[0x55] >> 16, 512);
        assert_eq!((r[0x55] >> 8) & 0xFF, 16);
        assert_eq!(r[0x55] & 0xFF, 50);
        let other = r[0x0C] & !0x10;
        apply_wb(&mut r, false);
        assert_eq!((r[0x0C], r[0x55], r[0x56]), (other, 0, 0), "the other streams bits stay");
    }

    #[test]
    fn no_audio_microphone_or_time_stamps_in_any_record() {
        // T-B6-23, B6.11: `streams` bit 3 stays 0, so no microphone packets; bits 2 (DDC
        // audio, 0017) and 5 (time stamps, 0004 point 1) too; whatever the other inputs.
        for b in 0..32u8 {
            let p = Params {
                fw_version: 0,
                tx_implemented: b & 1 != 0,
                tx_calibrated: b & 2 != 0,
                rate_384: b & 4 != 0,
                rx_rates: if b & 8 != 0 { Some(0x0F) } else { None },
            };
            let mut r = build(&p);
            apply_wb(&mut r, b & 16 != 0);
            apply_rx(&mut r, p.rate_384, p.rx_rates);
            assert_eq!(r[0x0C] & 0b10_1100, 0, "{b}");
        }
    }

    #[test]
    fn tx_bits() {
        let r = rec();
        assert_eq!(r[0x20], 0b0_1101); // present, arm required, mode class required; not implemented, not calibrated
        assert_eq!(r[0x0C] & 2, 0);
        let r = build(&Params { fw_version: 0, tx_implemented: true, tx_calibrated: false, rate_384: false, rx_rates: None });
        assert_eq!(r[0x20], 0b0_1111);
        // Bit 4 is never set while bit 1 is 0 (0039).
        let r = build(&Params { fw_version: 0, tx_implemented: false, tx_calibrated: true, rate_384: false, rx_rates: None });
        assert_eq!(r[0x20] & 0x10, 0);
    }

    #[test]
    fn unused_bits_the_calibration_block_and_the_version_1_1_words_t_b4_10_t_b4_12() {
        // T-B4-10: unused bits and entries are 0. T-B4-12: cap_version 1.2, cap_length 208, mgmt
        // 0x1C530001, regmap_version 1.0; status_fill and clock_ref from the record itself.
        let r = rec();
        assert_eq!((r[0x01], r[0x02], r[0x03], r[0x52]), (0x0001_0002, 208, 0x0001_0000, 0x1C53_0001));
        // T-B4-12 (0142): ddc0_keyed_max 0 until the run on the emulator keying and DDC0 build has
        // shown 48 (Annex P); that build alone carries 48 as its value under test (ad70470b).
        assert_eq!(r[0xCF], if cfg!(feature = "emu-keys-ddc0") { 48 } else { 0 }, "ddc0_keyed_max");
        assert_eq!(r[0x20] >> 5, 0, "tx bits 5-31");
        assert_eq!(r[0x53] >> 7, 0, "streams bits 7-31");
        assert_eq!(r[0x54], 100, "link: 100 Mbit/s, nothing else");
        assert_eq!(r[0xB9], crate::telemetry::STATUS_FILL, "status_fill");
        assert_eq!(r[0xBA], 0, "clock_ref");
        assert!(r[0x59..0xB9].iter().all(|&v| v == 0), "the cal_power block with no set");
        // fw-m2's R1: the words build does not write (the reserved words, the unused RX range
        // entries 3-4, cal_supply_c with no set) are 0, and the unused bits of level, streams, atu
        // and atu_range.
        for i in [0x06, 0x07, 0x18, 0x19, 0x1A, 0x1B, 0x55, 0x56, 0x58] {
            assert_eq!(r[i], 0, "word {i:#04x}");
        }
        assert_eq!(r[0x0B] & !0x11, 0, "level: bits 0 and 4 only");
        assert_eq!(r[0x0C] >> 2, 0, "streams: bits 2-31");
        assert_eq!(r[0x1D] >> 4, 0, "atu: bits 4-31");
        assert_eq!(r[0x1E] >> 24, 0, "atu_range: bits 24-31");
    }

    #[test]
    fn bands_table_a3_0() {
        let r = rec();
        assert_eq!(r[0x21], 10);
        assert_eq!((r[0x22], r[0x23], r[0x24]), (1_800_000, 2_000_000, (1000 << 16) | 250));
        assert_eq!((r[0x22 + 27], r[0x23 + 27]), (50_000_000, 54_000_000));
        // T-A1-28: while P-PWR-2 is pending the 50 MHz entry's power word is 0 (0079); with the
        // build's P-PWR-2, P50 and its AM field (0087; the emulator keying build's 90 W: 900, 225).
        let want = if cfg!(feature = "emu-keys") { (900 << 16) | 225 } else { 0 };
        assert_eq!(r[0x24 + 27], want);
        // Unused band entries are 0.
        assert!(r[0x22 + 30..0x52].iter().all(|&v| v == 0));
    }

    #[test]
    fn band_limits_take_the_lower_of_built_in_and_c3_0085() {
        use g7250_proto::mgmt::payload::Config;
        let mut c = Config::factory();
        c.band_limit[4] = Some(50); // 5 W on 14 MHz
        let mut b = [0u8; 256];
        let n = c.encode(&mut b).unwrap();
        let l = band_limits_mw(&b[..n]);
        assert_eq!((l[4], l[2]), (5_000, 100_000));
        assert_eq!(l[9], if cfg!(feature = "emu-keys") { 90_000 } else { 0 }, "50 MHz: P50 built in (0 W until P-PWR-2)");
        assert_eq!(band_limits_mw(&[0xFF; 3]), [0; TX_BANDS.len()], "no decode: 0 everywhere");
    }

    #[test]
    fn the_50_mhz_entry_takes_p50_and_its_am_field_from_the_builds_p_pwr_2_0079_0087() {
        let entry = TX_BANDS[9];
        assert_eq!((entry.0, entry.1), (50_000_000, 54_000_000));
        match crate::calset::values::BUILD_P_PWR_2 {
            // The emulator keying build: the simulated P50 of 90 W; AM 22.5 W (P50 / 4 below 25 W).
            Some(v) => {
                let p = crate::calset::PPwr2::decode(v).unwrap();
                assert_eq!(entry.2 as u32 * 100, p.max_50mhz_mw);
                assert_eq!((entry.2, entry.3), (900, 225));
            }
            // A release: 0 W until P-PWR-2 (0079).
            None => assert_eq!((entry.2, entry.3), (0, 0)),
        }
        // fw-m2's N1: only a value that decodes gives P50; a 60-byte value that does not (here
        // all zero: S1 not above 1.0), or none, leaves 50 MHz at 0 W.
        let mut good = [0u8; 60];
        for (i, x) in [2_000u32, 3_000, 1_000, 50_000, 60_000, 70_000, 80_000, 5_000, 10_500, 11_730, 15_870, 50_000, 50_000, 25_000, 90_000].iter().enumerate() {
            good[4 * i..4 * i + 4].copy_from_slice(&x.to_be_bytes());
        }
        assert_eq!(p50_of(Some(&good)), 900);
        let mut bad = good;
        bad[0..4].copy_from_slice(&0u32.to_be_bytes());
        assert!(crate::calset::PPwr2::decode(&bad).is_err());
        assert_eq!((p50_of(Some(&bad)), p50_of(Some(&[0; 60])), p50_of(None)), (0, 0, 0));
        // The AM rule on its own: 25 W, or P50 / 4 if lower.
        for (p50, am) in [(0u16, 0u16), (400, 100), (900, 225), (1000, 250), (2000, 250)] {
            assert_eq!(if p50 / 4 < 250 { p50 / 4 } else { 250 }, am, "{p50}");
        }
    }
}
