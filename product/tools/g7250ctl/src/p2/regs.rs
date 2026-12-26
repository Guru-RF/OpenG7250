// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! G7250 register map, host side (Table B8-2, Table B8-3).

pub const CAP_REQUEST: u16 = 0x0100;
pub const STREAM_STATUS: u16 = 0x0101;
pub const LINK_STATUS: u16 = 0x0102;
pub const WRITE_STATUS: u16 = 0x0103;
pub const TX_ARM_TOKEN: u16 = 0x0200;
pub const TX_ARM: u16 = 0x0201;
pub const TX_ARM_STATE: u16 = 0x0202;
pub const TX_STATE: u16 = 0x0203;
pub const TX_MODE_CLASS: u16 = 0x0204;
pub const KEYED_TIMEOUT: u16 = 0x0205;
pub const WATCHDOG_STATE: u16 = 0x0206;
pub const SAFETY_STATE: u16 = 0x0210;
pub const FAULT_CODE: u16 = 0x0211;
pub const FAULT_FLAGS: u16 = 0x0212;
pub const FAULT_CLASS: u16 = 0x0213;
pub const TRIP_COUNT: u16 = 0x0214;
pub const FAULT_CLEAR: u16 = 0x0215;
pub const LIMIT_STATUS: u16 = 0x0220;
pub const LIMIT_INHIBIT: u16 = 0x0221;
pub const LIMIT_TX_TIME: u16 = 0x0230;
pub const LIMIT_FWD_POWER: u16 = 0x0231;
pub const LIMIT_SWR: u16 = 0x0232;
pub const LIMIT_PA_TEMP: u16 = 0x0233;
pub const TLM_PA_TEMP: [u16; 4] = [0x0300, 0x0301, 0x0302, 0x0303];
pub const TLM_PA_CURRENT: u16 = 0x0304;
pub const TLM_SUPPLY_CURRENT: u16 = 0x0305;
pub const TLM_SWR: u16 = 0x0306;
pub const SENSOR_VALID: u16 = 0x0307;
/// Preamplifier off (0) or on (1) (0101; group 6, absent until P-RF-4).
pub const RX_PREAMP: u16 = 0x0600;
/// Attenuation applied in dB \[7:0\] and preamplifier on, bit 8 (0101; group 6).
pub const FRONTEND_STATE: u16 = 0x0601;
pub const ATU_TUNE: u16 = 0x0400;
pub const ATU_STATE: u16 = 0x0401;
/// ATU bypass (0) or in line (1) (0100; `NOT_CALIBRATED` until P-ATU-1).
pub const ATU_MODE: u16 = 0x0402;
pub const ANT_STATE: u16 = 0x0500;
/// The antenna connector to use (0099; `READ_ONLY` until P-ANT-1).
pub const ANT_SELECT: u16 = 0x0501;

/// `ARM_MAGIC` = "G7TX" (B8.6).
pub const ARM_MAGIC: u32 = 0x4737_5458;

/// Every register of Table B8-2 with its name and whether it is read-only (RO).
pub const TABLE: &[(u16, &str, bool)] = &[
    (CAP_REQUEST, "CAP_REQUEST", false),
    (STREAM_STATUS, "STREAM_STATUS", true),
    (LINK_STATUS, "LINK_STATUS", true),
    (WRITE_STATUS, "WRITE_STATUS", true),
    (TX_ARM_TOKEN, "TX_ARM_TOKEN", true),
    (TX_ARM, "TX_ARM", false),
    (TX_ARM_STATE, "TX_ARM_STATE", true),
    (TX_STATE, "TX_STATE", true),
    (TX_MODE_CLASS, "TX_MODE_CLASS", false),
    (KEYED_TIMEOUT, "KEYED_TIMEOUT", false),
    (WATCHDOG_STATE, "WATCHDOG_STATE", true),
    (SAFETY_STATE, "SAFETY_STATE", true),
    (FAULT_CODE, "FAULT_CODE", true),
    (FAULT_FLAGS, "FAULT_FLAGS", true),
    (FAULT_CLASS, "FAULT_CLASS", true),
    (TRIP_COUNT, "TRIP_COUNT", true),
    (FAULT_CLEAR, "FAULT_CLEAR", false),
    (LIMIT_STATUS, "LIMIT_STATUS", true),
    (LIMIT_INHIBIT, "LIMIT_INHIBIT", true),
    (LIMIT_TX_TIME, "LIMIT_TX_TIME", false),
    (LIMIT_FWD_POWER, "LIMIT_FWD_POWER", false),
    (LIMIT_SWR, "LIMIT_SWR", false),
    (LIMIT_PA_TEMP, "LIMIT_PA_TEMP", false),
    (0x0300, "TLM_PA_TEMP0", true),
    (0x0301, "TLM_PA_TEMP1", true),
    (0x0302, "TLM_PA_TEMP2", true),
    (0x0303, "TLM_PA_TEMP3", true),
    (TLM_PA_CURRENT, "TLM_PA_CURRENT", true),
    (TLM_SUPPLY_CURRENT, "TLM_SUPPLY_CURRENT", true),
    (TLM_SWR, "TLM_SWR", true),
    (SENSOR_VALID, "SENSOR_VALID", true),
    (RX_PREAMP, "RX_PREAMP", false),
    (FRONTEND_STATE, "FRONTEND_STATE", true),
    (ATU_TUNE, "ATU_TUNE", false),
    (ATU_STATE, "ATU_STATE", true),
    (ATU_MODE, "ATU_MODE", false),
    (ANT_STATE, "ANT_STATE", true),
    (ANT_SELECT, "ANT_SELECT", false),
];

/// The sensor registers of group 3, in CSV column order. A radio has those its record's
/// `tlm_desc` names (B4.8: "a register is present when it has a descriptor"), and SENSOR_VALID.
pub const TELEMETRY: [u16; 8] = [0x0300, 0x0301, 0x0302, 0x0303, TLM_PA_CURRENT, TLM_SUPPLY_CURRENT, TLM_SWR, SENSOR_VALID];

/// The SENSOR_VALID bits a telemetry register's value needs (B8-2: bit n as record `telemetry`
/// bit n, bit 7 PA temperature sensors 1-3): PA temperature 0 bit 2, sensors 1-3 bit 7, PA
/// current bit 5, supply current bit 4, SWR bits 0 and 1 (forward and reverse).
pub fn valid_bits(addr: u16) -> u32 {
    match addr {
        0x0300 => 1 << 2,
        0x0301..=0x0303 => 1 << 7,
        TLM_PA_CURRENT => 1 << 5,
        TLM_SUPPLY_CURRENT => 1 << 4,
        TLM_SWR => 0b11,
        _ => 0,
    }
}

/// A telemetry register's value as a CSV cell may show it: absent when not read, and when
/// SENSOR_VALID (if read) does not hold its bits: an invalid value is not a 0. TLM_SWR 0 is "not
/// valid" too (fw/v2: the SWR needs forward power above P_min).
pub fn telemetry_value(registers: &std::collections::BTreeMap<u16, u32>, addr: u16) -> Option<u32> {
    let v = *registers.get(&addr)?;
    if addr == TLM_SWR && v == 0 {
        return None;
    }
    match registers.get(&SENSOR_VALID) {
        Some(valid) if addr != SENSOR_VALID && valid & valid_bits(addr) != valid_bits(addr) => None,
        _ => Some(v),
    }
}

/// The record's `cap_length` (B4.8): the number of registers in it, header included; 0xCF (207)
/// for version 1.1.
pub const CAP_LENGTH: u16 = 0x0002;

/// A record address at or beyond `cap_length` (when known): absent (B4.8 rule 2). The record's
/// group is 0x0000-0x00EE (B8-1), but a radio has only the registers its `cap_length` counts.
pub fn beyond_record(addr: u16, cap_length: Option<u32>) -> bool {
    addr <= 0x00EE && cap_length.is_some_and(|n| addr as u32 >= n)
}

/// Read-only registers of Table B8-2 and the capability record (0x0000-0x00EE, B4.6). Only
/// these may be "read" by writing them (B8.4a); a write to any other address changes it.
pub fn is_read_only(addr: u16) -> bool {
    addr <= 0x00EE || TABLE.iter().any(|&(a, _, ro)| a == addr && ro)
}

pub fn name(addr: u16) -> Option<&'static str> {
    TABLE.iter().find(|r| r.0 == addr).map(|r| r.1)
}

/// A name of Table B8-2 or a hex address (0x0307 or 0307).
pub fn parse(s: &str) -> Option<u16> {
    if let Some(&(a, _, _)) = TABLE.iter().find(|r| r.1.eq_ignore_ascii_case(s)) {
        return Some(a);
    }
    u16::from_str_radix(s.strip_prefix("0x").unwrap_or(s), 16).ok()
}

/// Arm reject reason, `TX_ARM_STATE` \[15:8\] (Table B8-3).
pub fn arm_reject(code: u8) -> &'static str {
    match code {
        0 => "none",
        1 => "NOT_OWNER",
        2 => "NOT_RUNNING",
        3 => "WATCHDOG_DISABLED",
        4 => "IN_FAULT",
        5 => "INHIBITED",
        6 => "PTT_ACTIVE",
        7 => "LEVEL_NOT_ACTIVE",
        8 => "MAINTENANCE",
        9 => "NO_MODE_CLASS",
        10 => "BAD_TOKEN",
        11 => "TX_NOT_IMPLEMENTED",
        12 => "NOT_CALIBRATED",
        _ => "reserved",
    }
}

/// Stream reason, `STREAM_STATUS` \[6:0\] per byte (Table B8-3).
pub fn stream_reason(code: u8) -> &'static str {
    match code {
        0 => "none or running",
        1 => "not enabled by the host",
        2 => "not offered by this firmware",
        3 => "sample rate not offered",
        4 => "sample size not offered",
        5 => "data format not offered",
        6 => "time stamp or VITA-49 requested",
        7 => "wideband parameters not offered",
        // A link that is down counts as below 100 Mbit/s (B5.8); LINK_STATUS's speed tells which.
        8 => "link down or below 100 Mbit/s",
        9 => "run bit clear",
        10 => "update in progress",
        11 => "VNA mode requested",
        12 => "EER requested",
        13 => "frequency encoding mismatch",
        14 => "TX not calibrated",
        _ => "reserved",
    }
}

/// Write reject reason, `WRITE_STATUS` \[7:0\] (Table B8-3).
pub fn write_reject(code: u8) -> &'static str {
    match code {
        1 => "UNKNOWN_ADDRESS",
        2 => "READ_ONLY",
        3 => "NOT_OWNER",
        4 => "BAD_VALUE",
        5 => "LOOSER_LIMIT",
        6 => "BUSY",
        7 => "NOT_CLEARABLE",
        8 => "KEYED",
        9 => "NOT_ARMED",
        10 => "NOT_KEYABLE",
        11 => "NOT_CALIBRATED",
        _ => "reserved",
    }
}

/// The answer to an owner write of `asked` to `addr`, for a person: `Ok` with one line when that
/// value is in force; else the exit code and the refusal. `why` gives the operator's words for a
/// reject reason (Table B8-3) where the command has some; its name is always shown.
pub fn write_outcome(addr: u16, asked: u32, a: &super::session::WriteAnswer, why: &dyn Fn(u8) -> Option<String>) -> Result<String, (u8, String)> {
    let name = name(addr).map(str::to_string).unwrap_or_else(|| format!("0x{addr:04x}"));
    if let Some(r) = a.reject {
        let text = why(r).map(|t| format!(": {t}")).unwrap_or_default();
        let shown = a.value.map(|v| format!(" (in force: {})", describe(addr, v))).unwrap_or_default();
        return Err((crate::exit::STATUS, format!("{name} {asked} refused, {}{text}{shown}", write_reject(r))));
    }
    let Some(v) = a.value else {
        return Err((crate::exit::NO_REPLY, format!("{name} {asked}: no answer from the radio")));
    };
    let shown = describe(addr, v);
    if v != asked {
        return Err((crate::exit::STATUS, format!("{name} {asked}: the radio answered {v} ({shown})")));
    }
    Ok(format!("{name} {asked}: in force ({shown})"))
}

/// `LINK_STATUS` for a person (Table B8-2; B5.8, spec b57999f). A link that is down, for any
/// cause (a CH394 reset by the firmware included), reads speed 0 with refusal reason 1; speed 0
/// is what tells it from a slow link. So reason 1 says "link down" at speed 0, and "link below
/// 100 Mbit/s" only with a real speed under 100.
pub fn link_status(v: u32) -> String {
    let speed = v & 0xFFFF;
    let reason = v >> 24;
    let mut s = if speed == 0 { "link down".to_string() } else { format!("{speed} Mbit/s{}", if v & 1 << 16 != 0 { " full duplex" } else { "" }) };
    match reason {
        0 => {}
        1 if speed == 0 => s.push_str(", session refused: link down"),
        1 if speed < 100 => s.push_str(", session refused: link below 100 Mbit/s"),
        1 => s.push_str(", session refused (reason 1, link below 100 Mbit/s, at a speed not below it)"),
        r => s.push_str(&format!(", session refused (reason {r}, reserved)")),
    }
    if v & 1 << 17 != 0 {
        s.push_str(", non-default P2 port not honoured");
    }
    s
}

/// One line on a register value, decoded where Table B8-2 gives a layout.
pub fn describe(addr: u16, v: u32) -> String {
    let stream = |b: u8| format!("{}{}", if b & 0x80 != 0 { "running" } else { "stopped" }, if b & 0x7F != 0 { format!(" ({})", stream_reason(b & 0x7F)) } else { String::new() });
    match addr {
        STREAM_STATUS => format!("DDC0 {}, DUC0 {}", stream(v as u8), stream((v >> 8) as u8)),
        LINK_STATUS => link_status(v),
        WRITE_STATUS => format!("0x{:04x} rejected: {} (count {})", v >> 16, write_reject(v as u8), (v >> 8) as u8),
        TX_ARM_STATE => format!(
            "{}; last reject {}; last drop {}; generation {}",
            match v & 0xF {
                0 => "disarmed",
                1 => "armed",
                2 => "inhibited",
                _ => "reserved",
            },
            arm_reject((v >> 8) as u8),
            (v >> 16) as u8,
            v >> 24
        ),
        TX_STATE => format!("{}keyed; last unkey reason {}", if v & 1 != 0 { "" } else { "not " }, (v >> 16) as u8),
        WATCHDOG_STATE => format!("written {}, effective {}{}", v & 1, (v >> 1) & 1, if v & 4 != 0 { ", no General packet yet" } else { "" }),
        0x0300..=0x0303 => format!("{} m°C", v as i32),
        TLM_PA_CURRENT | TLM_SUPPLY_CURRENT => format!("{} mA", v as i32),
        LIMIT_TX_TIME => format!("{v} ms"),
        LIMIT_FWD_POWER => format!("{v} mW"),
        TLM_SWR => if v == 0 { "not valid".into() } else { format!("SWR {:.3}", v as f64 / 1000.0) },
        SENSOR_VALID => format!("0b{:08b}", v),
        RX_PREAMP => match v {
            0 => "off".into(),
            1 => "on".into(),
            x => format!("{x} (not a setting)"),
        },
        FRONTEND_STATE => format!("attenuation {} dB, preamplifier {}", v & 0xFF, if v & 1 << 8 != 0 { "on" } else { "off" }),
        ATU_STATE => match v {
            0 => "off or bypassed".into(),
            1 => "in line".into(),
            2 => "tuning".into(),
            3 => "tuned".into(),
            4 => "failed (the last tune did not end tuned)".into(),
            5 => "unknown (latches not written until P-ATU-1)".into(),
            x => format!("{x} (reserved)"),
        },
        ATU_MODE => match v {
            0 => "bypass".into(),
            1 => "in line".into(),
            x => format!("{x} (not a mode)"),
        },
        ANT_STATE => match v & 0xFF {
            0 => "unknown (0 until P-ANT-1)".into(),
            n => format!("connector {n}"),
        },
        ANT_SELECT => match v {
            0 => "none selected (0 until P-ANT-1)".into(),
            n => format!("connector {n}"),
        },
        _ => format!("0x{v:08x}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_only_set_holds_no_writable_register() {
        for w in [CAP_REQUEST, TX_ARM, TX_MODE_CLASS, KEYED_TIMEOUT, FAULT_CLEAR, LIMIT_TX_TIME, LIMIT_FWD_POWER, LIMIT_SWR, LIMIT_PA_TEMP, ATU_TUNE] {
            assert!(!is_read_only(w), "0x{w:04x}");
        }
        for r in TELEMETRY.iter().chain(&[STREAM_STATUS, TX_ARM_TOKEN, TX_ARM_STATE, 0x0000, 0x00EE]) {
            assert!(is_read_only(*r), "0x{r:04x}");
        }
        assert!(!is_read_only(0x00EF), "reserved");
        assert!(!is_read_only(0x0399), "not in the table");
    }

    #[test]
    fn names_and_addresses() {
        assert_eq!(parse("sensor_valid"), Some(0x0307));
        assert_eq!(parse("0x0202"), Some(0x0202));
        assert_eq!(parse("0306"), Some(0x0306));
        assert_eq!(name(0x0301), Some("TLM_PA_TEMP1"));
        assert!(describe(TX_ARM_STATE, 12 << 8).contains("NOT_CALIBRATED"));
        assert_eq!(describe(STREAM_STATUS, 2), "DDC0 stopped (not offered by this firmware), DUC0 stopped");
        // The record ends at cap_length; the rest of its group is absent.
        assert!(!beyond_record(0x00CE, Some(0xCF)) && beyond_record(0x00CF, Some(0xCF)) && beyond_record(0x00B9, Some(0xB9)));
        assert!(!beyond_record(0x00EE, None), "unknown length: as asked");
        assert!(!beyond_record(0x0101, Some(0xCF)), "not a record register");
        // A telemetry value counts only with its SENSOR_VALID bits.
        let mut r: std::collections::BTreeMap<u16, u32> = [(0x0300, 31_500), (TLM_SWR, 1500)].into();
        assert_eq!((telemetry_value(&r, 0x0300), telemetry_value(&r, 0x0301)), (Some(31_500), None), "no SENSOR_VALID read: as read");
        r.insert(SENSOR_VALID, 0b100);
        assert_eq!((telemetry_value(&r, 0x0300), telemetry_value(&r, TLM_SWR), telemetry_value(&r, SENSOR_VALID)), (Some(31_500), None, Some(0b100)));
        r.insert(SENSOR_VALID, 0b11);
        assert_eq!((telemetry_value(&r, 0x0300), telemetry_value(&r, TLM_SWR)), (None, Some(1500)));
        // TLM_SWR 0: not valid, whatever SENSOR_VALID says.
        r.insert(TLM_SWR, 0);
        assert_eq!(telemetry_value(&r, TLM_SWR), None);
        assert_eq!(describe(ATU_STATE, 5), "unknown (latches not written until P-ATU-1)");
        assert_eq!((parse("atu_mode"), is_read_only(ATU_MODE), describe(ATU_MODE, 1).as_str()), (Some(0x0402), false, "in line"));
        assert_eq!(describe(ANT_STATE, 0), "unknown (0 until P-ANT-1)");
        assert_eq!((parse("rx_preamp"), is_read_only(RX_PREAMP), is_read_only(FRONTEND_STATE)), (Some(0x0600), false, true));
        assert_eq!(describe(FRONTEND_STATE, 1 << 8 | 10), "attenuation 10 dB, preamplifier on");
        assert_eq!(describe(ANT_STATE, 2), "connector 2");
        assert_eq!((parse("ant_select"), is_read_only(ANT_SELECT)), (Some(0x0501), false));
        assert_eq!(describe(ANT_SELECT, 0), "none selected (0 until P-ANT-1)");
    }

    /// B5.8 (spec b57999f): refusal reason 1 at speed 0 is a link down (any cause, a CH394 reset
    /// included), never a speed fault; "below 100 Mbit/s" only with a real speed.
    #[test]
    fn link_status_tells_a_link_down_from_a_slow_link() {
        let full = 1 << 16;
        assert_eq!(describe(LINK_STATUS, 1 << 24), "link down, session refused: link down");
        assert!(!describe(LINK_STATUS, 1 << 24).contains("100 Mbit/s"));
        assert_eq!(describe(LINK_STATUS, 1 << 24 | 10), "10 Mbit/s, session refused: link below 100 Mbit/s");
        assert_eq!(describe(LINK_STATUS, 1 << 24 | full | 10), "10 Mbit/s full duplex, session refused: link below 100 Mbit/s");
        assert_eq!(describe(LINK_STATUS, full | 100), "100 Mbit/s full duplex");
        assert_eq!(describe(LINK_STATUS, 0), "link down");
        assert_eq!(describe(LINK_STATUS, 1 << 17 | full | 100), "100 Mbit/s full duplex, non-default P2 port not honoured");
        assert_eq!(describe(LINK_STATUS, 2 << 24 | 100), "100 Mbit/s, session refused (reason 2, reserved)");
        assert_eq!(describe(STREAM_STATUS, 8 << 8 | 8), "DDC0 stopped (link down or below 100 Mbit/s), DUC0 stopped (link down or below 100 Mbit/s)");
    }

    #[test]
    fn write_outcomes() {
        use crate::p2::session::WriteAnswer;
        let none = |_| None;
        assert_eq!(write_outcome(ANT_STATE, 2, &WriteAnswer { value: Some(2), reject: None }, &none), Ok("ANT_STATE 2: in force (connector 2)".into()));
        let (code, text) = write_outcome(ATU_TUNE, 1, &WriteAnswer { value: Some(0), reject: Some(11) }, &|r| (r == 11).then(|| "not before P-ATU-1".to_string())).unwrap_err();
        assert_eq!((code, text.as_str()), (crate::exit::STATUS, "ATU_TUNE 1 refused, NOT_CALIBRATED: not before P-ATU-1 (in force: 0x00000000)"));
        assert_eq!(write_outcome(ATU_TUNE, 1, &WriteAnswer::default(), &none).unwrap_err().0, crate::exit::NO_REPLY);
        assert_eq!(write_outcome(0x07f0, 1, &WriteAnswer { value: None, reject: Some(1) }, &none), Err((crate::exit::STATUS, "0x07f0 1 refused, UNKNOWN_ADDRESS".into())));
        assert!(write_outcome(ATU_TUNE, 1, &WriteAnswer { value: Some(0), reject: None }, &none).unwrap_err().1.contains("answered 0"));
    }
}
