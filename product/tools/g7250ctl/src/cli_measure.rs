// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! `g7250ctl measure ...`: the measurement tools of Annex P.

use std::fs::OpenOptions;
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

use clap::Subcommand;
use g7250ctl::measure::rx::{self, RateResult};
use g7250ctl::measure::{pwr, sen, spectrum};
use g7250ctl::p2::regs;
use g7250ctl::p2::session::{self, Incoming, KeyPermit, Setup};
use g7250ctl::calset::backup_text;
use g7250ctl::reads;
use g7250ctl::transport::{self, Client, Policy};
use g7250ctl::{exit, writes};

use crate::cli_p2::Target;
use crate::cli_write::SecretArg;
use crate::{fail, Outcome};

#[derive(Subcommand)]
pub enum MeasureCmd {
    /// P-SEN logger: at each point, type what the reference instruments show; the radio's raw
    /// status words and telemetry registers are captured over a window and written as one CSV
    /// row. Runs a receive-only session; never arms or keys; writes nothing to the radio.
    #[command(after_help = "Example (RUNBOOK):\n  g7250ctl measure sen HOST --out sen.csv --ref supply_v --ref temp_c")]
    Sen {
        #[command(flatten)]
        target: Target,
        /// CSV file to write; it must not exist.
        #[arg(long, value_name = "FILE")]
        out: PathBuf,
        /// Name of a reference value typed at each point (for example supply_v, fwd_w,
        /// temp_c). Repeatable; one CSV column each.
        #[arg(long = "ref", value_name = "NAME")]
        refs: Vec<String>,
        /// Capture window per point, in seconds.
        #[arg(long, default_value_t = 1.0, value_name = "S")]
        window: f64,
        /// Read the point lines from this file instead of the keyboard.
        #[arg(long, value_name = "FILE")]
        points: Option<PathBuf>,
    },
    /// P-SEN-1 step 2.2, supply constant (measurement-protocols.md 2.2): no RF. At each supply
    /// setting, type it and what the DMM shows (`LABEL supply_set_mV=13800 dmm_mV=13795`); the
    /// tool takes 20 supply words from the High Priority status and writes one CSV row. Runs a
    /// receive-only session; never arms or keys; writes nothing to the radio.
    #[command(after_help = "Example (RUNBOOK):\n  g7250ctl measure supply HOST --out supply.csv")]
    Supply {
        #[command(flatten)]
        target: Target,
        /// CSV file to write; it must not exist.
        #[arg(long, value_name = "FILE")]
        out: PathBuf,
        /// Read the point lines from this file instead of the keyboard.
        #[arg(long, value_name = "FILE")]
        points: Option<PathBuf>,
    },
    /// The P-SEN-1 data file (measurement-protocols.md 0.5, 2): from the supply CSV (2.2) and
    /// the power CSV of the keyed steps (2.3 to 2.5), the fits of B9.3, the checks of protocol
    /// 2 and the Table P-2 encoding, written as <mac>-P-SEN-1-<UTC>Z.json in --out-dir. The
    /// unit, its build and tx_band_count are read from the radio (IDENTIFY, P2 discovery, the
    /// record); nothing is written to it. A failed check gives verdict "fail", no encoded
    /// value, and exit 1.
    #[command(after_help = "Example (RUNBOOK):\n  g7250ctl measure sen1-file HOST --meta meta.txt --supply supply.csv --power pwr-2.3.csv --power pwr-2.5-25.csv --n-divisor N --coupler C --out-dir .")]
    Sen1File {
        #[command(flatten)]
        target: Target,
        /// The operator's meta file: operator, serial, supply_mV, ambient_mC, equipment lines.
        #[arg(long, value_name = "FILE")]
        meta: PathBuf,
        /// The CSV of `measure supply`.
        #[arg(long, value_name = "FILE")]
        supply: Option<PathBuf>,
        /// A power CSV of the keyed steps (`measure pwr`, 2.3 to 2.5). Repeatable: the files are
        /// taken together and must have the same columns.
        #[arg(long, value_name = "FILE")]
        power: Vec<PathBuf>,
        /// N, the ADC full-scale divisor, from the HIS (HIS-11). Without it the file is written
        /// with check 2.1-N failed.
        #[arg(long, value_name = "N", value_parser = clap::value_parser!(u16).range(1..))]
        n_divisor: Option<u16>,
        /// Coupler position from the HIS (HIS-08): 1 between PA and ATU, 2 antenna side.
        #[arg(long, value_name = "C", value_parser = clap::value_parser!(u8).range(1..=2))]
        coupler: Option<u8>,
        /// The HIS shows envelope samples reach the firmware (HIS-11): a peak detector is kind 2.
        #[arg(long)]
        envelope_samples: bool,
        /// Re-derive each power file's raw columns from its words file (<FILE>.words.csv) with
        /// this settle time after the PTT edge, in ms (protocol 3's response time, if longer
        /// than the sweep's 50 ms).
        #[arg(long, value_name = "MS")]
        settle_ms: Option<f64>,
        /// Folder for the data file; the file must not exist.
        #[arg(long, value_name = "DIR")]
        out_dir: PathBuf,
    },
    /// The P-RX-2 data file (measurement-protocols.md 0.5, 1): from the logic capture (1.1), the
    /// candidate parameter file, and the result files of the two `measure rx` runs (1.2; the
    /// second after a power cycle with --compare). Checks 1.1-a to 1.1-c, 1.2-a to 1.2-e,
    /// 1.3-a and 1.3-b; written as <mac>-P-RX-2-<UTC>Z.json in --out-dir. The unit and its
    /// build are read from the radio; nothing is written to it. A failed check gives verdict
    /// "fail", no encoded value, and exit 1.
    #[command(after_help = "Example (RUNBOOK):\n  g7250ctl measure rx1-file HOST --meta meta.txt --params cand.txt --capture capture.csv --run1 rx-1.txt --run2 rx-2.txt --out-dir .")]
    Rx1File {
        #[command(flatten)]
        target: Target,
        /// The operator's meta file, as for sen1-file.
        #[arg(long, value_name = "FILE")]
        meta: PathBuf,
        /// The candidate parameter file (the --params of measure rx).
        #[arg(long, value_name = "FILE")]
        params: PathBuf,
        /// The capture CSV of 1.1 (columns in README).
        #[arg(long, value_name = "FILE")]
        capture: PathBuf,
        /// The --result file of the first measure rx run.
        #[arg(long, value_name = "FILE")]
        run1: PathBuf,
        /// The --result file of the second run, after a power cycle, with --compare.
        #[arg(long, value_name = "FILE")]
        run2: PathBuf,
        /// Folder for the data file; the file must not exist.
        #[arg(long, value_name = "DIR")]
        out_dir: PathBuf,
    },
    /// The P-PWR-1 data file (measurement-protocols.md 0.5, 6.2): from the CSVs of the keyed
    /// sweeps (`measure pwr --section 6.2`; a second run gives the repeats of 6.2-b), the mean
    /// forward power per drive and band, checks 6.2-a to 6.2-e and the Table P-4 bytes, written
    /// as <mac>-P-PWR-1-<UTC>Z.json in --out-dir. The unit, its build and the TX ranges are read
    /// from the radio; nothing is written to it. A failed check gives verdict "fail", no encoded
    /// value, and exit 1.
    #[command(after_help = "Example (RUNBOOK):\n  g7250ctl measure pwr1-file HOST --meta meta.txt --sweep pwr-6.2-a.csv --sweep pwr-6.2-b.csv --out-dir .")]
    Pwr1File {
        #[command(flatten)]
        target: Target,
        /// The operator's meta file, as for sen1-file.
        #[arg(long, value_name = "FILE")]
        meta: PathBuf,
        /// A sweep CSV of `measure pwr`. Repeatable: every run of 6.2 for this unit.
        #[arg(long = "sweep", value_name = "FILE", required = true)]
        sweeps: Vec<PathBuf>,
        /// Re-derive the raw columns from each sweep's words file with this settle time, in ms.
        /// The P-PWR-1 value is the wattmeter's, so only the readings' raw columns change.
        #[arg(long, value_name = "MS")]
        settle_ms: Option<f64>,
        /// Folder for the data file; the file must not exist.
        #[arg(long, value_name = "DIR")]
        out_dir: PathBuf,
    },
    /// Check data files against measurement-protocols.md 0.5 and the value forms ctl knows
    /// (P-RX-2, P-SEN-1, P-PWR-1): fields and types, integer units, the readings' `used`, the
    /// verdict and `encoded` rules and the file name. Every deviation is listed; exit 1 if any
    /// file has one. Reads only the files, from any tool.
    #[command(after_help = "Example (RUNBOOK):\n  g7250ctl measure check DAYDIR/0200000000aa-P-SEN-1-20261215T100000Z.json")]
    Check {
        /// The data files.
        #[arg(required = true, value_name = "FILE")]
        files: Vec<PathBuf>,
    },
    /// Receive level log (P-RX-2 level per rate, P-SEN-5): at each point, type the signal
    /// generator's level and frequency (`LABEL dbm=-73 hz=14001000`) or `LABEL off`. At every
    /// rate DDC0 is tuned to --f0 and captured; one CSV row per point and rate holds the raw
    /// values and the tone's level, so that the level at ADC full scale can be fitted offline.
    /// Runs a receive-only session; never arms or keys; writes nothing to the radio. After the
    /// stop it prints the session's unintended DDC0 loss beside GET_STATS rx_lost (0130).
    #[command(after_help = "Example (RUNBOOK):\n  g7250ctl measure rxlevel HOST --out rxlevel.csv --f0 HZ --iq rxlevel-iq")]
    Rxlevel {
        #[command(flatten)]
        target: Target,
        /// CSV file to write; it must not exist.
        #[arg(long, value_name = "FILE")]
        out: PathBuf,
        /// DDC0 centre frequency in Hz.
        #[arg(long, value_name = "HZ")]
        f0: u64,
        /// DDC0 rate in ksps, offered by the record. Repeatable; without it, every offered rate.
        #[arg(long = "rate", value_name = "KSPS")]
        rates: Vec<u16>,
        /// Samples per capture (at least 1024).
        #[arg(long, default_value_t = 16384, value_name = "N", value_parser = clap::value_parser!(u32).range(1024..=1_048_576))]
        samples: u32,
        /// Read the point lines from this file instead of the keyboard.
        #[arg(long, value_name = "FILE")]
        points: Option<PathBuf>,
        /// Keep every capture as text (`I Q` per line) in this new folder.
        #[arg(long, value_name = "DIR")]
        iq: Option<PathBuf>,
    },
    /// T-B6-28 confirmation of a candidate P-RX-2 (Annex P "P-RX-2 route"). The stored set is saved
    /// to --backup first. The candidate then goes in fw/v2's candidate form (source
    /// "p-rx-2-candidate", P-RX-2 alone): a test build takes it into RAM, a product build answers
    /// 48. At every rate in the file the tool tunes DDC0 to F0, asks for the generator at F0 +
    /// DELTA and then F0 - DELTA, and measures the offset, the image and the level. The store is
    /// written only with --keep after a pass; the candidate ends at the next reset or calibration
    /// write. Never arms or keys. Needs the prx2-candidate test build, the FPGA bus permit, and
    /// the radio session set-up of HIS 90. After the verdict it prints (and puts in the result
    /// file) the session's unintended DDC0 loss beside GET_STATS rx_lost (0130).
    #[command(after_help = "Example (RUNBOOK):\n  g7250ctl measure rx HOST --secret-file F --params cand.txt --f0 HZ --backup rx-backup.txt --result rx-1.txt --meter --rf-off-mw MW\n  g7250ctl measure rx HOST --secret-file F --params cand.txt --f0 HZ --backup rx-backup-2.txt --result rx-2.txt --compare rx-1.txt")]
    Rx {
        #[command(flatten)]
        target: Target,
        #[command(flatten)]
        secret: SecretArg,
        /// The candidate parameter file (see README).
        #[arg(long, value_name = "FILE")]
        params: PathBuf,
        /// DDC0 centre frequency F0 in Hz.
        #[arg(long, value_name = "HZ")]
        f0: u64,
        /// Tone offset DELTA in Hz.
        #[arg(long, default_value_t = 1000.0, value_name = "HZ")]
        delta: f64,
        /// Samples per capture (a power of two is used).
        #[arg(long, default_value_t = 65536, value_name = "N")]
        samples: usize,
        /// Where to save the current calibration set; must not exist.
        #[arg(long, value_name = "FILE")]
        backup: PathBuf,
        /// Write the per-rate results here (must not exist), for the repeat after a power cycle.
        #[arg(long, value_name = "FILE")]
        result: Option<PathBuf>,
        /// Compare with the result file of an earlier run (the repeat after a power cycle).
        #[arg(long, value_name = "FILE")]
        compare: Option<PathBuf>,
        /// Keep the candidate in the calibration set if this run passes.
        #[arg(long)]
        keep: bool,
        /// At the end, ask the wattmeter's highest forward reading during the run (1.2-a), in
        /// mW; needs --rf-off-mw.
        #[arg(long, requires = "rf_off_mw")]
        meter: bool,
        /// The limit for the wattmeter reading, in mW (P_rf_off, pending P-RF-3: the bench's
        /// choice until it is set).
        #[arg(long, value_name = "MW")]
        rf_off_mw: Option<f64>,
    },
    /// P-PWR-2 sweep: every --freq with every --drive. At each step DUC0 and the drive are set
    /// and the sensors logged (one CSV row). Without --key this is the dry run: every step but
    /// the key (the session limits are written and the arm is tried and reported, nothing is
    /// keyed). --key keys a carrier for --key-ms per step, and is refused unless record tx
    /// bit 4 is 1 and the arm is accepted. PTT is held only while a step lasts. With --meter the
    /// wattmeter reading is asked after each step. The sweep stops on any fault, and on each
    /// frequency at the band limit (the record's band maximum, or --power-limit-mw if lower).
    /// A keyed sweep starts at drive 25 or below and rises on each frequency (0105 item 4).
    /// Keying only under the radio session rules (HIS 90), into a dummy load, with ON8ST's go.
    #[command(after_help = "Example (RUNBOOK):\n  g7250ctl measure pwr HOST --out pwr-dry.csv --freq HZ --drive N\n  g7250ctl measure pwr HOST --out pwr-6.2-a.csv --key --power-limit-mw 5000 --drive-cap 25 --meter --section 6.2 --freq HZ --drive 0 --drive 16")]
    Pwr {
        #[command(flatten)]
        target: Target,
        /// CSV file to write; it must not exist.
        #[arg(long, value_name = "FILE")]
        out: PathBuf,
        /// TX frequency in Hz, inside a TX range of the record. Repeatable.
        #[arg(long = "freq", value_name = "HZ", required = true)]
        freqs: Vec<u64>,
        /// DUC0 drive level 0-255 (High Priority byte 345). Repeatable.
        #[arg(long = "drive", value_name = "N", required = true)]
        drives: Vec<u8>,
        /// Key: transmit a carrier at every step. Without it nothing is keyed.
        #[arg(long)]
        key: bool,
        /// Key time per step in ms: 100 to 2000, and up to 10000 in --section 4.1 (protocol 4
        /// step 1, zero I&Q).
        #[arg(long, default_value_t = 300, value_name = "MS", value_parser = clap::value_parser!(u64).range(100..=10_000))]
        key_ms: u64,
        /// Session limit on forward power, PEP, in mW (LIMIT_FWD_POWER, B8; at most 100000, the
        /// highest the radio takes). Needed with --key.
        #[arg(long, value_name = "MW", value_parser = clap::value_parser!(u32).range(1..=100_000))]
        power_limit_mw: Option<u32>,
        /// I&Q amplitude of the carrier as a fraction of full scale.
        #[arg(long, default_value_t = 0.5, value_name = "F")]
        amplitude: f64,
        /// TX mode class for the arm (B10.3): 1 SSB, 2 CW, 3 AM, 4 FM.
        #[arg(long, default_value_t = 4, value_name = "C", value_parser = clap::value_parser!(u32).range(1..=4))]
        mode_class: u32,
        /// Sensor window per step without a key, in seconds.
        #[arg(long, default_value_t = 1.0, value_name = "S")]
        window: f64,
        /// Pause after each keyed step, in seconds (cooling).
        #[arg(long, default_value_t = 2.0, value_name = "S")]
        rest: f64,
        /// Ask the wattmeter reading after each step (`fwd_mW=V [rev_mW=V]`, `q` stops). Needed
        /// with --key: the drive rises only after the wattmeter has been read.
        #[arg(long)]
        meter: bool,
        /// Read the wattmeter lines from this file instead of the keyboard (implies --meter).
        #[arg(long, value_name = "FILE")]
        readings: Option<PathBuf>,
        /// The protocols file section the rows belong to: 2.3, 2.4-cw, 2.4-two_tone, 2.5, 6.2, 5,
        /// 6.1 or 4.1. Needed with --key; a dry run is "dry". 6.1 (the PA bias) and 4.1 (protocol 4
        /// step 1) key zero I&Q only (--amplitude 0) at the drive cap in force, and no power file
        /// takes their rows; 4.1 keys up to 10 s (--key-ms 10000).
        #[arg(long, value_name = "S")]
        section: Option<String>,
        /// The passing P-RF-path file (protocol 0.7). Needed to key 50 MHz in --section 5 under
        /// --measurement (0128): 50 MHz keys at the flag's cap, and only with its TX filter bit
        /// confirmed in this file.
        #[arg(long, value_name = "FILE")]
        rf_path: Option<PathBuf>,
        /// The passing P-SEN-1 data file. Needed with --rf-path for the 50 MHz step (5-sen1, spec
        /// 98b5fb00): with one set per band, the radio's forward reading at 50.1 MHz, converted
        /// with the file's 50 MHz set, must be within 5 % of the wattmeter at each step. When the
        /// stored set holds P-SEN-1, it must be this file's.
        #[arg(long, value_name = "FILE")]
        psen1: Option<PathBuf>,
        /// The drive cap in force (0105 item 4: at most 25 at the first setting after a reset,
        /// raised between sessions; 255 once the set holds P-PWR-1). Needed with --key: a drive
        /// above it is refused, since the radio would key it at the cap. With --measurement it is
        /// also the drive cap the flag is set with.
        #[arg(long, value_name = "N")]
        drive_cap: Option<u8>,
        /// Key under the measurement flag of a measurement build (0105) instead of a complete
        /// calibration set: the flag is set just before the session with the cap of
        /// --power-limit-mw and --drive-cap (needs the secret), and the session end clears it.
        #[arg(long, requires = "key")]
        measurement: bool,
        /// Allow a power cap above 5 W or a drive cap above 25 (0105 item 4: only as a raise
        /// between sessions, after the external meter was read at the cap in force).
        #[arg(long, requires = "measurement")]
        raise: bool,
        /// Rehearse a keyed sweep (--key) without keying: every check of the keyed command runs
        /// (the 0105 guards, the record, the band rules, the session limits, the arm, the
        /// wattmeter lines), but the measurement flag is not set, PTT is never pressed, and the
        /// rows are written as section "dry", so no data file takes them.
        #[arg(long, requires = "key")]
        dry_run: bool,
        #[command(flatten)]
        secret: SecretArg,
        /// The load on the antenna port in ohm (50; 25 or 100 for 2.5).
        #[arg(long, default_value_t = 50, value_name = "OHM", value_parser = clap::value_parser!(u32).range(1..=1000))]
        load_ohm: u32,
        /// What each key sends: cw, or two-tone (two equal tones, PEP as the CW carrier at
        /// --amplitude; with --section 2.4-two_tone, which needs it, or --section 5).
        #[arg(long, default_value = "cw", value_name = "S", value_parser = ["cw", "two-tone"])]
        signal: String,
        /// The spacing of the two tones in Hz (2.4: 1 kHz).
        #[arg(long, default_value_t = 1000.0, value_name = "HZ")]
        tone_spacing_hz: f64,
    },
    /// The P-SEN-2 data file (protocol 3; Table P-4, board): the read period of every sensor from
    /// the step 1 log, the response and detection times from the operator's sensor file, the
    /// checks, and the Table P-1 bytes for the spec change. Nothing is written to the radio.
    #[command(after_help = "Example (RUNBOOK):\n  g7250ctl measure sen2-file HOST --meta meta.txt --log p-sen-2-3.1.csv --sensors p-sen-2-sensors.csv --out-dir .")]
    Sen2File {
        #[command(flatten)]
        target: Target,
        /// The operator's meta file: operator, serial, supply_mV, ambient_mC, equipment lines.
        #[arg(long, value_name = "FILE")]
        meta: PathBuf,
        /// The `measure sensors-log` CSV with step 1 (label 3.1: unkeyed, 10 per second, 60 s,
        /// during a P2 session or with the measurement flag set).
        #[arg(long, value_name = "FILE")]
        log: PathBuf,
        /// The sensor file, one row per sensor: kind, index, step, measured_us, detection_ms,
        /// reaction_us, processing_us, raw_low, raw_high (the plausible raw range, low below
        /// high; 0137), note.
        #[arg(long, value_name = "FILE")]
        sensors: PathBuf,
        /// Folder for the data file; the file must not exist.
        #[arg(long, value_name = "DIR")]
        out_dir: PathBuf,
    },
    /// The P-SEN-3 data file (protocol 4; Table P-4): the "RF while not keyed" threshold, t_blank
    /// and the shortest CW element gap, from the logged forward words, the leakage and unkey
    /// readings, and the P-SEN-1 and P-SEN-2 data files.
    #[command(after_help = "Example (RUNBOOK):\n  g7250ctl measure sen3-file HOST --meta meta.txt --log p-sen-3.csv --leakage leakage.csv --unkeys unkeys.csv --psen1 P-SEN-1.json --psen2 P-SEN-2.json --kind unit --out-dir .")]
    Sen3File {
        #[command(flatten)]
        target: Target,
        /// The operator's meta file: operator, serial, supply_mV, ambient_mC, equipment lines.
        #[arg(long, value_name = "FILE")]
        meta: PathBuf,
        /// The `measure sensors-log` CSV with steps 1 (label 4.1-B per tx_band B), 2 (label
        /// 4.2, unkeyed) and the 600 s of 4-c (label 4.3).
        #[arg(long, value_name = "FILE")]
        log: PathBuf,
        /// The leakage per band (step 1): band_index, freq_Hz, leakage_dBm (at the load), note.
        #[arg(long, value_name = "FILE")]
        leakage: PathBuf,
        /// The scope times per unkey (step 3): t_send_release_us, t_below_threshold_us, note.
        #[arg(long, value_name = "FILE")]
        unkeys: PathBuf,
        /// The P-SEN-1 data file that passed: the forward law.
        #[arg(long, value_name = "FILE")]
        psen1: PathBuf,
        /// The P-SEN-2 data file that passed: the forward read period.
        #[arg(long, value_name = "FILE")]
        psen2: PathBuf,
        /// P_rf_off of P-RF-3, once set (check 4-a; without it 4-a stays open).
        #[arg(long, value_name = "MW")]
        p_rf_off_mw: Option<u32>,
        /// unit or board (0094: per unit if the leakage differs per unit).
        #[arg(long, value_name = "KIND", value_parser = ["unit", "board"])]
        kind: String,
        /// Folder for the data file; the file must not exist.
        #[arg(long, value_name = "DIR")]
        out_dir: PathBuf,
    },
    /// P-PWR-2, the limit values (protocol 5): the data file from the steps' rows and the chosen
    /// fields. A board value (0094 (b)): nothing is written to the radio; on a pass Table P-3's
    /// 60 bytes are printed for the spec change. The keyed steps run with `measure pwr --key
    /// --section 5`, their readings typed into the rows.
    #[command(after_help = "Example (RUNBOOK):\n  g7250ctl measure pwr2-file HOST --meta meta.txt --rows limits.csv --out-dir 5")]
    Pwr2File {
        #[command(flatten)]
        target: Target,
        /// The operator's meta file: operator, serial, supply_mV, ambient_mC, equipment lines.
        #[arg(long, value_name = "FILE")]
        meta: PathBuf,
        /// One row per step: field (s1_s2, p_min, temp, uv, p_ssb_mean, max_50mhz), run (1 or 2),
        /// band_index, freq_hz, supply_mv, drive, fwd_mw, pep_mw, swr_meter, swr_radio,
        /// harmonic2_dbc, imd_dbc, tc_mc, chosen, value, rating_source, note (optional
        /// sensor_raw, source, sensor_mc). A chosen field is a row with chosen true, its value and
        /// rating_source.
        #[arg(long, value_name = "FILE")]
        rows: PathBuf,
        /// Folder for the data file; the file must not exist.
        #[arg(long, value_name = "DIR")]
        out_dir: PathBuf,
    },
    /// P-PWR-5, the PA bias (protocol 6.1): the data file from the steps' rows. Per channel (2,
    /// 7, 8) the last code whose rise in supply current, over that channel at 0, is at or below
    /// its target. Kind unit: on a pass it prints the `calibration add` line.
    #[command(after_help = "Example (RUNBOOK):\n  g7250ctl measure pwr5-file HOST --meta meta.txt --rows bias.csv --psen3 4/MAC-P-SEN-3-STAMP.json --out-dir 6.1")]
    Pwr5File {
        #[command(flatten)]
        target: Target,
        /// The operator's meta file: operator, serial, supply_mV, ambient_mC, equipment lines.
        #[arg(long, value_name = "FILE")]
        meta: PathBuf,
        /// One row per step: run (1, or 2 after a power cycle), channel (2, 7, 8), code,
        /// supply_current_ma (the bench instrument), target_ma (HIS-12, per channel), keyed
        /// (true), note; optional raw_current with source (the radio's word, information only).
        #[arg(long, value_name = "FILE")]
        rows: PathBuf,
        /// The P-SEN-3 data file of protocol 4 (check 6.1-b: its step 1 rows were logged with
        /// these codes). Without it 6.1-b stays open: protocol 4 runs after 6.1 on the radio
        /// day, so write this file again then.
        #[arg(long, value_name = "FILE")]
        psen3: Option<PathBuf>,
        /// Folder for the data file; the file must not exist.
        #[arg(long, value_name = "DIR")]
        out_dir: PathBuf,
    },
    /// P-RF-3 in threshold mode (mode 0) from protocol 4 step 5, the RF-gone decay (0116): the
    /// data file from the scope's unkey times. A board value: nothing is written to the radio;
    /// its Table P-4 bytes are printed for the spec change. The measurement build stays in mode 1
    /// (0.7); this only feeds a later mode-0 P-RF-3.
    #[command(after_help = "Example (RUNBOOK):\n  g7250ctl measure rf3-file HOST --meta meta.txt --decays decays.csv --rf-path 3b/MAC-P-RF-path-STAMP.json --psen3 4/MAC-P-SEN-3-STAMP.json --out-dir 4.5")]
    Rf3File {
        #[command(flatten)]
        target: Target,
        /// The operator's meta file: operator, serial, supply_mV, ambient_mC, equipment lines.
        #[arg(long, value_name = "FILE")]
        meta: PathBuf,
        /// One row per unkey from step 3's scope traces, at the band maximum on each band:
        /// band_index, freq_hz, power_mw, t_unkey_us, t_below_p_rf_off_us, note.
        #[arg(long, value_name = "FILE")]
        decays: PathBuf,
        /// The P-RF-path data file of step 3b: the t_settle_us in force (check 4-d).
        #[arg(long, value_name = "FILE", required_unless_present = "t_settle_us", conflicts_with = "t_settle_us")]
        rf_path: Option<PathBuf>,
        /// The t_settle_us in force when it comes from the stored set's P-RF-2, not from 0.7.
        #[arg(long, value_name = "US")]
        t_settle_us: Option<u32>,
        /// The P-SEN-3 data file that passed: P_rf_off is its threshold_mw (the lowest 0119
        /// allows; ON8ST's choice, O5).
        #[arg(long, value_name = "FILE", required_unless_present = "p_rf_off_mw", conflicts_with = "p_rf_off_mw")]
        psen3: Option<PathBuf>,
        /// P_rf_off in mW instead of the P-SEN-3 threshold, only if a later decision sets another.
        #[arg(long, value_name = "MW")]
        p_rf_off_mw: Option<u32>,
        /// Folder for the data file; the file must not exist.
        #[arg(long, value_name = "DIR")]
        out_dir: PathBuf,
    },
    /// Protocol 0.7 (0123, 0125, 0127), the unkeyed RF-path checks, in five steps.
    /// - filter: check 1. RF_PATH_TEST (0x0071) selects each TX filter bit, unkeyed with the PA DAC
    ///   in reset, renewed every second while you listen and sweep the generator; you type the
    ///   relay heard and the edge, and each becomes a row of --rows.
    /// - settle: check 2. Each change between adjacent confirmed bands, and receive to transmit and
    ///   back, as a pair of commands; the reply's uptime aligns the scope; you type the settle time.
    /// - atu: step 5, after checks 1-3. One 5-byte RF_PATH_TEST per ATU latch bit (PD13, PG2,
    ///   PG5; frame 0, T/R 0); you type the relay heard and, for PD13 bits 4-5, the antenna port.
    ///   No safe latch value is known: afterwards the radio refuses every arm until the next
    ///   start, and DC power is removed before any keyed step (0127).
    /// - send: step 6. Check 2's receive and transmit states in turn, while a passive probe of
    ///   1 MOhm or more watches the rear SEND contact; you type its levels and what you found.
    /// - record: the P-RF-path data file from the rows (board: nothing written to the radio).
    ///
    /// Always ends with frame 0, T/R 0. --dry-run prints the commands, or the record, and sends
    /// and writes nothing.
    #[command(after_help = "Examples (RUNBOOK):\n  g7250ctl measure rfpath HOST --step filter --rows rf-path.csv --dry-run\n  g7250ctl measure rfpath HOST --step filter --rows rf-path.csv --secret-file F\n  g7250ctl measure rfpath HOST --step settle --rows rf-path.csv --secret-file F\n  g7250ctl measure rfpath HOST --step atu --rows rf-path.csv --dry-run\n  g7250ctl measure rfpath HOST --step send --rows rf-path.csv --secret-file F\n  g7250ctl measure rfpath HOST --step record --rows rf-path.csv --meta meta.txt --check1-method receive_path --out-dir 3b")]
    Rfpath {
        #[command(flatten)]
        target: Target,
        /// filter (check 1), settle (check 2), atu (step 5), send (step 6) or record (the data
        /// file).
        #[arg(long, value_name = "STEP", value_parser = ["filter", "settle", "atu", "send", "record"])]
        step: String,
        #[command(flatten)]
        secret: SecretArg,
        /// The rows, one CSV: check, band_index, bit, relay_clicked, edge_hz, from, to, settle_us,
        /// latch, antenna_port, send_line, send_mV_rx, send_mV_tx, pull_up. filter, settle, atu and
        /// send add theirs to it (made with its header if missing); record reads it. Typed by
        /// hand, a 0.7-1 row per bit tried (relay_clicked empty when none clicked; edge_hz 3 dB
        /// below the passband level, empty when none); a 0.7-2 row per change (from and to:
        /// "band N", "rx" or "tx"; settle_us in whole us); a 0.7-4 row per latch bit (latch PD13,
        /// PG2 or PG5; bit 0-7; antenna_port ANT1, ANT2 or empty, PD13 bits 4-5 only); a 0.7-5 row
        /// per SEND reading (levels in whole mV, empty when not read; pull_up empty or what was
        /// used). A file of the first eight columns still serves checks 1-3.
        #[arg(long, value_name = "FILE")]
        rows: PathBuf,
        /// filter: only these tx_band entries (repeatable; all when not given).
        #[arg(long = "band", value_name = "N")]
        bands: Vec<usize>,
        /// record: the operator's meta file (operator, serial, supply_mV, ambient_mC, equipment).
        #[arg(long, value_name = "FILE", required_if_eq("step", "record"))]
        meta: Option<PathBuf>,
        /// record: how check 1 read the filter, receive_path or power_meter.
        #[arg(long, value_name = "M", value_parser = ["receive_path", "power_meter"], required_if_eq("step", "record"))]
        check1_method: Option<String>,
        /// record: folder for the data file; the file must not exist.
        #[arg(long, value_name = "DIR", required_if_eq("step", "record"))]
        out_dir: Option<PathBuf>,
        /// Send nothing and write nothing: print the command sequence (filter, settle) or the
        /// checks and the value (record).
        #[arg(long)]
        dry_run: bool,
    },
    /// Log the raw sensor words (GET_SENSORS_RAW, 0098) at a fixed rate, for protocols 3 and 4:
    /// one CSV row per sensor per reply. Read only, no secret, no P2 session, so it runs beside a
    /// keyed sweep of `measure pwr`.
    #[command(after_help = "Example (RUNBOOK):\n  g7250ctl measure sensors-log HOST --out p-sen-2-3.1.csv --label 3.1 --rate 10 --seconds 60\n  g7250ctl measure sensors-log HOST --out p-sen-3.csv --label 4.2 --seconds 10 --append")]
    SensorsLog {
        #[command(flatten)]
        target: Target,
        /// The CSV to write; it must not exist, unless --append.
        #[arg(long, value_name = "FILE")]
        out: PathBuf,
        /// Add this run's rows to an existing log (protocol 4 keeps 4.1-B, 4.2 and 4.3 in one
        /// file): its header must be the logger's, and the label must not be in it yet.
        #[arg(long)]
        append: bool,
        /// The protocol step this run logs (3.1, 3.3, 4.1-B for tx_band B, 4.2, 4.3): the derivations select
        /// rows by it.
        #[arg(long, value_name = "TEXT")]
        label: String,
        /// Polls per second (3.1: 10).
        #[arg(long, default_value_t = 10.0, value_name = "HZ")]
        rate: f64,
        /// How long to log, in seconds (3.1: 60; 4.3: 600).
        #[arg(long, default_value_t = 60.0, value_name = "S")]
        seconds: f64,
    },
    /// The measurement flag of a measurement build (SET_MEASUREMENT_FLAG 0x0070, 0105): set it
    /// with a forward-power cap and a drive cap, or clear it. A release answers 16. Refused while
    /// a P2 session runs; every reset, session end and fault entry clears it.
    #[command(after_help = "Example (RUNBOOK):\n  g7250ctl measure flag HOST --secret-file F --cap-mw 5000 --drive-cap 25")]
    Flag {
        #[command(flatten)]
        target: Target,
        #[command(flatten)]
        secret: SecretArg,
        /// The forward-power cap in mW PEP (at most 5000 at the first setting, 0105 item 4).
        #[arg(long, value_name = "MW", value_parser = clap::value_parser!(u32).range(1..), required_unless_present = "clear")]
        cap_mw: Option<u32>,
        /// The drive cap, 0-255 on the P2 drive scale (at most 25 at the first setting, 0105 item 4).
        #[arg(long, default_value_t = 25, value_name = "N")]
        drive_cap: u8,
        /// Allow a power cap above 5 W or a drive cap above 25 (a raise between sessions).
        #[arg(long)]
        raise: bool,
        /// Clear the flag instead.
        #[arg(long, conflicts_with = "cap_mw")]
        clear: bool,
    },
}

pub fn run(_json: bool, policy: Policy, cmd: &MeasureCmd) -> Outcome {
    match cmd {
        MeasureCmd::Sen3File { target, meta, log, leakage, unkeys, psen1, psen2, p_rf_off_mw, kind, out_dir } => sen3_file_cmd(
            policy,
            target,
            &Sen3Args { meta, log, leakage, unkeys, psen1, psen2, p_rf_off_mw: *p_rf_off_mw, kind, out_dir },
        ),
        MeasureCmd::Sen2File { target, meta, log, sensors, out_dir } => sen2_file_cmd(policy, target, meta, log, sensors, out_dir),
        MeasureCmd::Pwr2File { target, meta, rows, out_dir } => pwr2_file_cmd(policy, target, meta, rows, out_dir),
        MeasureCmd::Pwr5File { target, meta, rows, psen3, out_dir } => pwr5_file_cmd(policy, target, meta, rows, psen3.as_deref(), out_dir),
        MeasureCmd::Rf3File { target, meta, decays, rf_path, t_settle_us, psen3, p_rf_off_mw, out_dir } => rf3_file_cmd(policy, target, meta, decays, (rf_path.as_deref(), *t_settle_us), psen3.as_deref(), *p_rf_off_mw, out_dir),
        MeasureCmd::Rfpath { target, step, secret, rows, bands, meta, check1_method, out_dir, dry_run } => match step.as_str() {
            "record" => rfpath_cmd(
                policy,
                target,
                &RfpathArgs { meta: meta.as_deref().expect("clap"), rows, method: check1_method.as_deref().expect("clap"), out_dir: out_dir.as_deref().expect("clap"), dry_run: *dry_run },
            ),
            s => rfpath_test_cmd(policy, target, secret, rows, s, bands, *dry_run),
        },
        MeasureCmd::SensorsLog { target, out, label, rate, seconds, append } => sensors_log_cmd(policy, target, out, label, *rate, *seconds, *append),
        MeasureCmd::Flag { target, secret, cap_mw, drive_cap, raise, clear } => {
            let (cap, drive_cap) = if *clear { (0, 0) } else { (cap_mw.expect("clap: --cap-mw or --clear"), *drive_cap) };
            g7250ctl::measurement::guard(cap, drive_cap, *raise, &[]).map_err(|e| (exit::USAGE, e))?;
            let s = secret.load()?;
            let radio = target.radio()?;
            let mut c = Client::on_port(policy.local_port).map_err(|e| (exit::ERROR, format!("cannot open a UDP socket: {e}")))?;
            c.policy = policy;
            let (in_force, drive_in_force) = g7250ctl::measurement::set(&mut c, radio.addr(7251), &s, cap, drive_cap).map_err(|e| (e.exit_code(), e.to_string()))?;
            if cap == 0 {
                println!("measurement flag cleared (cap in force {in_force} mW)");
            } else {
                println!("measurement flag set, cap in force {in_force} mW PEP (each band the lower of this and its own maximum), drive cap in force {drive_in_force}; the next session end, reset or fault entry clears it (0105 item 3)");
            }
            Ok(exit::OK)
        }
        MeasureCmd::Pwr { target, out, freqs, drives, key, key_ms, power_limit_mw, amplitude, mode_class, window, rest, meter, readings, section, rf_path, psen1, load_ohm, signal, tone_spacing_hz, drive_cap, measurement, raise, dry_run, secret } => pwr_cmd(
            policy,
            target,
            &PwrArgs {
                out,
                freqs,
                drives,
                key: *key,
                key_ms: *key_ms,
                power_limit_mw: *power_limit_mw,
                amplitude: *amplitude,
                mode_class: *mode_class,
                window: *window,
                rest: *rest,
                meter: *meter || readings.is_some(),
                readings: readings.as_deref(),
                section: section.as_deref(),
                rf_path: rf_path.as_deref(),
                psen1: psen1.as_deref(),
                load_ohm: *load_ohm,
                two_tone: (signal == "two-tone").then_some(*tone_spacing_hz),
                drive_cap: *drive_cap,
                measurement: *measurement,
                raise: *raise,
                dry_run: *dry_run,
                secret,
            },
        ),
        MeasureCmd::Rx { target, secret, params, f0, delta, samples, backup, result, compare, keep, meter, rf_off_mw } => rx_cmd(
            policy,
            target,
            secret,
            &RxArgs { params, f0: *f0, delta: *delta, samples: *samples, backup, result: result.as_deref(), compare: compare.as_deref(), keep: *keep, meter: rf_off_mw.filter(|_| *meter) },
        ),
        MeasureCmd::Rx1File { target, meta, params, capture, run1, run2, out_dir } => rx1_file_cmd(policy, target, &[meta, params, capture, run1, run2], out_dir),
        MeasureCmd::Pwr1File { target, meta, sweeps, settle_ms, out_dir } => pwr1_file_cmd(policy, target, meta, sweeps, *settle_ms, out_dir),
        MeasureCmd::Check { files } => {
            let mut bad = 0;
            for f in files {
                let text = std::fs::read_to_string(f).map_err(|e| (exit::USAGE, format!("{}: {e}", f.display())))?;
                let d = g7250ctl::measure::check::check(&f.to_string_lossy(), &text);
                if d.is_empty() {
                    println!("{}: ok", f.display());
                } else {
                    bad += 1;
                    println!("{}: {} deviation(s)", f.display(), d.len());
                    d.iter().for_each(|x| println!("  {x}"));
                }
            }
            if bad == 0 { Ok(exit::OK) } else { Err((exit::STATUS, format!("{bad} of {} files deviate from measurement-protocols.md 0.5", files.len()))) }
        }
        MeasureCmd::Supply { target, out, points } => supply_cmd(policy, target, out, points.as_deref()),
        MeasureCmd::Sen1File { target, meta, supply, power, n_divisor, coupler, envelope_samples, settle_ms, out_dir } => sen1_file_cmd(
            policy,
            target,
            &Sen1Args { meta, supply: supply.as_deref(), power, n_divisor: *n_divisor, coupler: *coupler, envelope_samples: *envelope_samples, settle_ms: *settle_ms, out_dir },
        ),
        MeasureCmd::Rxlevel { target, out, f0, rates, samples, points, iq } => rxlevel_cmd(policy, target, out, *f0, rates, *samples as usize, points.as_deref(), iq.as_deref()),
        MeasureCmd::Sen { target, out, refs, window, points } => {
            if let Some(r) = refs.iter().find(|r| r.is_empty() || !r.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')) {
                return Err((exit::USAGE, format!("--ref {r:?}: letters, digits and _ only")));
            }
            // Check the address before the CSV file is made.
            target.radio()?;
            let mut file = OpenOptions::new().write(true).create_new(true).open(out).map_err(|e| (exit::USAGE, format!("{}: {e}", out.display())))?;
            writeln!(file, "{}", sen::csv_header(refs)).map_err(|e| (exit::ERROR, e.to_string()))?;
            let rx = point_lines(points.as_deref())?;
            let sock = transport::bind(policy.local_port).map_err(|e| (exit::ERROR, format!("cannot open a UDP socket: {e}")))?;
            let mut s = target.session(sock)?;
            s.start(Setup { hw_timer: true, ddc0_rate: None, ddc0_hz: 0 }).map_err(|e| (exit::ERROR, e.to_string()))?;
            let mut say = |m: &str| {
                eprint!("{m}");
                let _ = std::io::stderr().flush();
            };
            let r = sen::log_points(&mut s, &rx, refs, Duration::from_secs_f64(window.max(0.05)), &mut file, &mut say);
            let stop = s.stop();
            let n = r.map_err(|e| (exit::ERROR, e.to_string()))?;
            stop.map_err(|e| (exit::ERROR, format!("stop not sent: {e}")))?;
            eprintln!("{n} points written to {}", out.display());
            Ok(exit::OK)
        }
    }
}

struct RxArgs<'a> {
    params: &'a std::path::Path,
    f0: u64,
    delta: f64,
    samples: usize,
    backup: &'a std::path::Path,
    result: Option<&'a std::path::Path>,
    compare: Option<&'a std::path::Path>,
    keep: bool,
    /// --meter with its limit (mW).
    meter: Option<f64>,
}

fn rx_cmd(policy: Policy, target: &Target, secret: &SecretArg, a: &RxArgs) -> Outcome {
    let text = std::fs::read_to_string(a.params).map_err(|e| (exit::USAGE, format!("{}: {e}", a.params.display())))?;
    let params = rx::parse_params(&text).map_err(|e| (exit::USAGE, format!("{}: {e}", a.params.display())))?;
    let previous = a.compare.map(|p| std::fs::read_to_string(p).map_err(|e| (exit::USAGE, format!("{}: {e}", p.display())))).transpose()?;
    let mut result_file = a.result.map(|p| OpenOptions::new().write(true).create_new(true).open(p).map_err(|e| (exit::USAGE, format!("{}: {e}", p.display())))).transpose()?;
    let secret = secret.load()?;
    let radio = target.radio()?;
    let mgmt = radio.addr(7251);
    let addr_text = mgmt.to_string();

    // 1. Keep the stored set (a read), then write the candidate: the T-B6-28 route of fw/v2 takes
    //    it into RAM only, never the store (CANDIDATE_SOURCE).
    // fw/v2 offers DDC0 only with a P-RX-2 and the FPGA bus permit together (record streams bit
    // 0). With a P-RX-2 already stored and bit 0 still 0, the closed bus gate is the only cause
    // left: no candidate can help. The record is asked before the management client opens and
    // after it closes: both use --local-port, and a port takes one socket at a time.
    let streams = |radio: g7250ctl::p2::session::Radio| -> Result<u32, (u8, String)> {
        let sock = g7250ctl::caps::socket_on(policy.local_port).map_err(|e| (exit::ERROR, format!("cannot open a UDP socket: {e}")))?;
        let r = g7250ctl::caps::request(&sock, radio.addr(7250), g7250ctl::caps::INTERVAL, g7250ctl::caps::TRIES, &mut g7250ctl::caps::Skipped::default()).map_err(|e| (exit::NO_REPLY, e.to_string()))?;
        Ok(r.get(0x0C).unwrap_or(0))
    };
    let streams_before = streams(radio)?;
    let mut c = Client::on_port(policy.local_port).map_err(|e| (exit::ERROR, format!("cannot open a UDP socket: {e}")))?;
    c.policy = policy;
    let old = reads::get_calibration(&mut c, mgmt).map_err(fail)?;
    if streams_before & 1 == 0 && old.entries.iter().any(|e| e.0 == rx::ENTRY_ID) {
        return Err((exit::STATUS, "DDC0 is not offered although the stored set holds a P-RX-2: the FPGA bus gate is closed (DDC0 needs P-RX-2 and the FPGA bus permit). Nothing was written.".into()));
    }
    let mut f = OpenOptions::new().write(true).create_new(true).open(a.backup).map_err(|e| (exit::USAGE, format!("{}: {e}", a.backup.display())))?;
    f.write_all(backup_text(&addr_text, &old).as_bytes()).and_then(|_| f.sync_all()).map_err(|e| (exit::ERROR, format!("{}: {e}", a.backup.display())))?;
    eprintln!("stored calibration set saved to {}", a.backup.display());
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as u32).unwrap_or(0);
    match writes::set_candidate(&mut c, mgmt, &secret, now, &rx::encode(&params)) {
        // fw/v2 answers every set with the SHA-256 of its payload as the id, so the reply cannot
        // tell a candidate from a stored set: the stored set's id, read back, can (it stays).
        Ok(_) => {
            let now_stored = reads::get_calibration(&mut c, mgmt).map_err(fail)?;
            if now_stored.id != old.id {
                return Err((exit::STATUS, format!("the radio stored the candidate as its calibration set instead of taking it into RAM (the stored id changed). Put the set back from {}: g7250ctl calibration restore ADDR --secret-file F --from {} --backup FILE2", a.backup.display(), a.backup.display())));
            }
            eprintln!("candidate {} taken ({} bytes, source \"{}\"): in RAM, the stored set unchanged", rx::ENTRY_ID, rx::encode(&params).len(), writes::CANDIDATE_SOURCE)
        }
        Err(g7250ctl::reads::Failure::Status(ans, _)) if ans.status_code == 48 => {
            return Err((exit::STATUS, "status 48: this build takes no P-RX-2 candidate (a product build; T-B6-28 needs the prx2-candidate test build). Nothing was written.".into()));
        }
        Err(e) => return Err(fail(e)),
    }
    drop(c);
    // DDC0 needs the candidate and the FPGA bus permit: still not offered means the gate is closed.
    if streams(radio)? & 1 == 0 {
        return Err((exit::STATUS, "DDC0 is still not offered with the candidate taken: the FPGA bus gate is closed (DDC0 needs P-RX-2 and the FPGA bus permit). The candidate stays in RAM until the next reset or calibration write; the stored set is unchanged.".into()));
    }

    // 2. Measure. The stored set was never written, so there is nothing to restore; with --keep
    //    and a pass, the stored set is written with the candidate (every other entry kept).
    let measured = rx_measure(policy, target, &params, a);
    let verdict = match &measured {
        Ok((results, rf, _)) => Some(rx::evaluate(results, a.f0, a.delta, rf)),
        Err(_) => None,
    };
    let keep = a.keep && verdict.as_ref().is_some_and(|v| v.pass);
    let kept = if keep {
        let mut c = Client::on_port(policy.local_port).map_err(|e| (exit::ERROR, format!("cannot open a UDP socket: {e}")))?;
        c.policy = policy;
        let mut entries: Vec<(String, Vec<u8>)> = old.entries.iter().filter(|e| e.0 != rx::ENTRY_ID).cloned().collect();
        entries.push((rx::ENTRY_ID.to_string(), rx::encode(&params)));
        // Right after the session's stop: a 57 (a session runs) is tried again (fw/v2).
        Some(writes::set_calibration_after_session(&mut c, mgmt, &secret, now, "g7250ctl measure rx: T-B6-28 passed", &entries).map(|_| ()).map_err(fail))
    } else {
        None
    };

    let (results, _, rx_lost) = measured.map_err(|e| (e.0, format!("{}; the stored calibration set is unchanged; the candidate stays in RAM until the next reset or calibration write (`g7250ctl restart ADDR --secret-file F` ends it)", e.1)))?;
    let verdict = verdict.expect("measured");
    for l in &verdict.lines {
        println!("{l}");
    }
    let mut pass = verdict.pass;
    let mut lines = verdict.lines.clone();
    // The radio's count of DDC0 loss beside this host's (0130); it judges nothing.
    println!("{rx_lost}");
    lines.push(rx_lost);
    if let Some(p) = previous {
        let (ok, l) = match rx::compare(&p, &results) {
            Ok(l) => (true, l),
            Err(l) => (false, l),
        };
        l.iter().for_each(|x| println!("repeat: {x}"));
        pass &= ok;
        lines.extend(l.iter().map(|x| format!("repeat: {x}")));
        let line = format!("1.2-e the results repeat after a power cycle: {}", if ok { "ok" } else { "FAIL" });
        println!("{line}");
        lines.push(line);
    }
    if let Some(f) = result_file.as_mut() {
        f.write_all(rx::result_text(&results, a.f0, a.delta, &lines).as_bytes()).map_err(|e| (exit::ERROR, e.to_string()))?;
    }
    match kept {
        Some(Ok(())) => println!("candidate written into the stored calibration set (PASS, --keep); the set before is in {}", a.backup.display()),
        Some(Err(x)) => return Err((x.0, format!("the run passed, but writing the stored set with the candidate failed ({}); the stored set is as in {}", x.1, a.backup.display()))),
        None => println!("the stored calibration set is unchanged; the candidate stays in RAM until the next reset or calibration write (`g7250ctl restart ADDR --secret-file F` ends it)"),
    }
    if pass { Ok(exit::OK) } else { Err((exit::STATUS, "T-B6-28 not met on this run".into())) }
}

/// The session part: the forward word idle with DDC0 off, then per rate: tune (the frame is
/// written), check DDC0 runs, and capture the tone above and below, watching the forward word
/// and TX_STATE throughout (1.2-a).
fn rx_measure(policy: Policy, target: &Target, params: &rx::Params, a: &RxArgs) -> Result<(Vec<RateResult>, rx::RfWatch, String), (u8, String)> {
    let io = |e: std::io::Error| (exit::ERROR, e.to_string());
    let sock = transport::bind(policy.local_port).map_err(|e| (exit::ERROR, format!("cannot open a UDP socket: {e}")))?;
    let mut s = target.session(sock)?;
    let rx_lost_before = s.rx_lost();
    let mut rf = rx::RfWatch::default();
    s.start(Setup { hw_timer: true, ddc0_rate: None, ddc0_hz: a.f0 }).map_err(io)?;
    rf.filled = g7250ctl::measure::capture::status_fill(&mut s).map_err(io)?.is_none_or(|f| f >> 5 & 1 == 1);
    // Idle: 0.5 s of status packets before any frame is written.
    s.pump(std::time::Instant::now() + Duration::from_millis(500), &mut |i| match i {
        Incoming::HpStatus(h) => rf.idle.add(h.forward_power),
        Incoming::Registers(p) => rf.keyed_seen |= p.iter().any(|(ad, v)| *ad == regs::TX_STATE && v & 1 != 0),
        _ => {}
    })
    .map_err(io)?;
    let (tx, lines) = mpsc::channel();
    std::thread::spawn(move || {
        for l in std::io::stdin().lock().lines() {
            let Ok(l) = l else { break };
            if tx.send(l).is_err() {
                break;
            }
        }
    });
    let mut results = Vec::new();
    let watch = |rf: &mut rx::RfWatch, i: &Incoming| match i {
        Incoming::HpStatus(h) => rf.run.add(h.forward_power),
        Incoming::Registers(p) => rf.keyed_seen |= p.iter().any(|(ad, v)| *ad == regs::TX_STATE && v & 1 != 0),
        _ => {}
    };
    for r in &params.rates {
        s.set_ddc0_rate(Some(r.ksps)).map_err(io)?;
        s.set_ddc0_hz(a.f0).map_err(io)?;
        s.pump(std::time::Instant::now() + Duration::from_millis(300), &mut |i| watch(&mut rf, i)).map_err(io)?;
        let st = s.read_ro(&[regs::STREAM_STATUS], Duration::from_millis(600)).map_err(io)?;
        let ddc = st.get(&regs::STREAM_STATUS).map(|v| *v as u8);
        if ddc.is_none_or(|b| b & 0x80 == 0) {
            let why = ddc.map(|b| regs::stream_reason(b & 0x7F)).unwrap_or("no STREAM_STATUS answer");
            return Err((exit::STATUS, format!("DDC0 does not run at {} ksps: {why} (reason 2: no P-RX-2 taken, or the FPGA bus gate closed)", r.ksps)));
        }
        let mut tones = Vec::new();
        for (sign, what) in [(1.0, "F0 + DELTA"), (-1.0, "F0 - DELTA")] {
            let hz = a.f0 as f64 + sign * a.delta;
            eprint!("{} ksps: set the generator to {what} = {hz:.0} Hz, then press Enter> ", r.ksps);
            loop {
                match lines.try_recv() {
                    Ok(_) => break,
                    Err(mpsc::TryRecvError::Empty) => s.pump(std::time::Instant::now() + Duration::from_millis(50), &mut |i| watch(&mut rf, i)).map_err(io)?,
                    Err(mpsc::TryRecvError::Disconnected) => return Err((exit::USAGE, "input ended before the run".into())),
                }
            }
            // Contiguous samples only: a sequence skip (B11.7) starts the block again.
            let mut block = g7250ctl::p2::ddcseq::Block::new(a.samples);
            let end = std::time::Instant::now() + Duration::from_secs_f64(a.samples as f64 / (r.ksps as f64 * 1e3) + 3.0);
            while !block.full() && std::time::Instant::now() < end {
                s.pump((std::time::Instant::now() + Duration::from_millis(100)).min(end), &mut |i| match i {
                    Incoming::Ddc(d) => block.ddc(d),
                    other => {
                        if let Incoming::HpStatus(h) = other {
                            block.status(h);
                        }
                        watch(&mut rf, other)
                    }
                })
                .map_err(io)?;
            }
            if block.tracker.eventful() {
                eprintln!("  {} ksps: {}", r.ksps, block.tracker.text());
            }
            let buf = block.samples;
            let t = spectrum::strongest_tone(&buf, r.ksps as f64 * 1e3, 50.0)
                .ok_or((exit::NO_REPLY, format!("{} ksps: {} samples received, too few to analyse", r.ksps, buf.len())))?;
            eprintln!("  tone at {:+.1} Hz, {:.2} dBFS, image {:.1} dB down", t.offset_hz, t.level_dbfs, t.image_db);
            tones.push(t);
        }
        results.push(RateResult { ksps: r.ksps, upper: tones[0], lower: tones[1] });
    }
    if let Some(limit) = a.meter {
        loop {
            eprint!("wattmeter: the highest forward reading during the run, fwd_mW=VALUE> ");
            let line = loop {
                match lines.try_recv() {
                    Ok(l) => break l,
                    Err(mpsc::TryRecvError::Empty) => s.pump(std::time::Instant::now() + Duration::from_millis(50), &mut |i| watch(&mut rf, i)).map_err(io)?,
                    Err(mpsc::TryRecvError::Disconnected) => return Err((exit::USAGE, "input ended before the wattmeter reading".into())),
                }
            };
            match pwr::parse_meter(&line) {
                Ok(Some(m)) => {
                    rf.meter = Some((m.fwd_mw, limit));
                    break;
                }
                Ok(None) => return Err((exit::USAGE, "stopped at the wattmeter prompt".into())),
                Err(e) => eprintln!("{e}"),
            }
        }
    }
    s.stop().map_err(io)?;
    eprintln!("forward word: idle {}..{}, during the run {}..{}", rf.idle.min, rf.idle.max, rf.run.min, rf.run.max);
    Ok((results, rf, s.rx_lost_line(rx_lost_before)))
}

struct PwrArgs<'a> {
    out: &'a std::path::Path,
    freqs: &'a [u64],
    drives: &'a [u8],
    key: bool,
    key_ms: u64,
    power_limit_mw: Option<u32>,
    amplitude: f64,
    mode_class: u32,
    window: f64,
    rest: f64,
    meter: bool,
    readings: Option<&'a std::path::Path>,
    section: Option<&'a str>,
    /// --rf-path: the passing P-RF-path file, for 50 MHz under 0128.
    rf_path: Option<&'a std::path::Path>,
    /// --psen1: the passing P-SEN-1 file, for 5-sen1 at the 50 MHz step.
    psen1: Option<&'a std::path::Path>,
    load_ohm: u32,
    /// --signal two-tone with its spacing.
    two_tone: Option<f64>,
    drive_cap: Option<u8>,
    measurement: bool,
    raise: bool,
    /// --dry-run: the keyed command's checks, nothing keyed and no flag set.
    dry_run: bool,
    secret: &'a SecretArg,
}

fn pwr_cmd(policy: Policy, target: &Target, a: &PwrArgs) -> Outcome {
    if a.key && a.power_limit_mw.is_none() {
        return Err((exit::USAGE, "--key needs --power-limit-mw (the session limit on forward power)".into()));
    }
    match (a.key, a.drive_cap) {
        (true, None) => return Err((exit::USAGE, "--key needs --drive-cap N, the drive cap in force (0105 item 4: at most 25 at first; 255 once the set holds P-PWR-1)".into())),
        (_, Some(cap)) => pwr::drive_cap_rule(a.drives, cap).map_err(|e| (exit::USAGE, e))?,
        _ => {}
    }
    if a.key && !a.meter {
        return Err((exit::USAGE, "--key needs --meter or --readings: the drive rises only after the wattmeter has been read (6.2)".into()));
    }
    let section = match (a.section, a.key) {
        (Some(s), _) if !pwr::SECTIONS.contains(&s) => return Err((exit::USAGE, format!("--section {s}: one of {}", pwr::SECTIONS.join(", ")))),
        (Some(s), _) => s,
        (None, true) => return Err((exit::USAGE, format!("--key needs --section ({})", pwr::SECTIONS.join(", ")))),
        (None, false) => "dry",
    };
    match (section == "2.4-two_tone", a.two_tone) {
        (true, None) => return Err((exit::USAGE, "--section 2.4-two_tone needs --signal two-tone".into())),
        (false, Some(_)) if section != "5" => return Err((exit::USAGE, "--signal two-tone is for --section 2.4-two_tone or 5 only".into())),
        (_, Some(s)) if !(10.0..=5000.0).contains(&s) => return Err((exit::USAGE, format!("--tone-spacing-hz {s}: 10 to 5000 Hz"))),
        _ => {}
    }
    if !(0.0..=1.0).contains(&a.amplitude) {
        return Err((exit::USAGE, "--amplitude is a fraction of full scale, 0 to 1".into()));
    }
    pwr::zero_iq_rule(section, a.amplitude, a.drives, a.drive_cap).map_err(|e| (exit::USAGE, e))?;
    if a.key_ms > pwr::max_key_ms(section) {
        return Err((exit::USAGE, format!("--key-ms {}: at most {} in --section {section} (10000 only in --section 4.1, protocol 4 step 1)", a.key_ms, pwr::max_key_ms(section))));
    }
    if a.measurement {
        // 0105 item 4, before anything is sent: the power cap and the drive cap (--key, which
        // --measurement needs, has made both present).
        g7250ctl::measurement::guard(a.power_limit_mw.unwrap_or(0), a.drive_cap.unwrap_or(0), a.raise, a.drives).map_err(|e| (exit::USAGE, e))?;
    }
    let radio = target.radio()?;
    // Preflight: the capability record gives the TX ranges and tx bits 1 and 4 (B4.8).
    let record = {
        let sock = g7250ctl::caps::socket_on(policy.local_port).map_err(|e| (exit::ERROR, format!("cannot open a UDP socket: {e}")))?;
        let mut skipped = g7250ctl::caps::Skipped::default();
        g7250ctl::caps::request(&sock, radio.addr(7250), g7250ctl::caps::INTERVAL, g7250ctl::caps::TRIES, &mut skipped).map_err(|e| (exit::NO_REPLY, e.to_string()))?
    };
    let regs_rec = record.registers().to_vec();
    let (implemented, calibrated) = pwr::tx_bits(&regs_rec);
    let bands = pwr::bands(&regs_rec);
    let steps = pwr::grid(a.freqs, a.drives, &bands).map_err(|e| (exit::USAGE, e))?;
    // 0128 (a): protocol 5 under the flag keys 50 MHz at the flag's cap, with its 0.7-confirmed bit.
    let mut fwd_check = None;
    let bands = if a.measurement && section == "5" {
        let cap = a.power_limit_mw.unwrap_or(0);
        let (open, opened) = pwr::open_50mhz(&bands, cap);
        if let Some(i) = opened.filter(|i| steps.iter().any(|s| pwr::band_index(&bands, s.duc_hz) == Some(*i))) {
            let file = a.rf_path.ok_or((exit::USAGE, format!("tx_band {i} (50 MHz) keys only with its TX filter bit confirmed by 0.7: give --rf-path FILE, the passing P-RF-path file (0128 item 2)")))?;
            let text = std::fs::read_to_string(file).map_err(|e| (exit::USAGE, format!("{}: {e}", file.display())))?;
            let rp = g7250ctl::preflight::RfPath::from_text(&file.to_string_lossy(), &text);
            if let Some(p) = rp.problems.first() {
                return Err((exit::USAGE, format!("--rf-path {}: {p}", file.display())));
            }
            let bit = pwr::confirmed_bit_rule(i, &rp.chain_a_bit).map_err(|e| (exit::USAGE, e))?;
            eprintln!("tx_band {i} (50 MHz): 0 W in the record; under the flag keyed at the cap, {cap} mW PEP (0128), filter bit {bit} confirmed in {}", file.display());
            // 5-sen1: the passing P-SEN-1 file, and the stored set's P-SEN-1 must be that file's.
            let p1 = a.psen1.ok_or((exit::USAGE, format!("tx_band {i} (50 MHz) needs --psen1 FILE, the passing P-SEN-1 data file (5-sen1, spec 98b5fb00)")))?;
            let text = std::fs::read_to_string(p1).map_err(|e| (exit::USAGE, format!("{}: {e}", p1.display())))?;
            let v = g7250ctl::json::parse(&text).map_err(|e| (exit::USAGE, format!("{}: {e}", p1.display())))?;
            fwd_check = pwr::FwdCheck::from_psen1(&v, i, bands.len()).map_err(|e| (exit::USAGE, format!("--psen1 {}: {e}", p1.display())))?;
            let encoded = v.get("encoded").and_then(g7250ctl::json::Value::str).unwrap_or_default().to_ascii_lowercase();
            let stored = {
                let mut c = Client::on_port(policy.local_port).map_err(|e| (exit::ERROR, format!("cannot open a UDP socket: {e}")))?;
                c.policy = policy;
                g7250ctl::reads::get_calibration(&mut c, radio.addr(7251)).map_err(|e| (e.exit_code(), format!("{e} (5-sen1 compares the stored P-SEN-1 with --psen1)")))?
            };
            if let Some((_, b)) = stored.entries.iter().find(|e| e.0 == "P-SEN-1") {
                let hex: String = b.iter().map(|x| format!("{x:02x}")).collect();
                if hex != encoded {
                    return Err((exit::STATUS, format!("5-sen1: the stored set's P-SEN-1 is not {}'s encoded value: give the file the set was written from", p1.display())));
                }
            }
            eprintln!("{}", match fwd_check {
                Some(_) => format!("5-sen1: each 50 MHz step's forward reading is held to the wattmeter within 5 % ({}'s tx_band {i} set)", p1.display()),
                None => format!("5-sen1: {} has one set (n = 1): nothing to check", p1.display()),
            });
        }
        open
    } else {
        bands
    };
    if a.key {
        pwr::keyed_rules(&steps, &bands).map_err(|e| (exit::USAGE, e))?;
    }
    eprintln!("record: TX implemented {implemented}, TX calibrated {calibrated}; {} steps", steps.len());
    if a.key && !calibrated && !a.measurement {
        return Err((exit::STATUS, "--key refused: record tx bit 4 is 0 (TX not calibrated, A1.12); run without --key for the dry run, or --measurement on a measurement build (0105)".into()));
    }
    let lines = if a.meter { Some(point_lines(a.readings)?) } else { None };
    let mut file = OpenOptions::new().write(true).create_new(true).open(a.out).map_err(|e| (exit::USAGE, format!("{}: {e}", a.out.display())))?;
    writeln!(file, "{}", pwr::csv_header()).map_err(|e| (exit::ERROR, e.to_string()))?;

    let io = |e: std::io::Error| (exit::ERROR, e.to_string());
    // 0105: the measurement flag is set just before the session (it is refused while one runs),
    // with the power cap of --power-limit-mw and the drive cap of --drive-cap; status 0 shows a
    // measurement build. Set this late, so that no earlier failure leaves it set without a
    // session end to clear it.
    let mut flag_set = false;
    if a.measurement && a.dry_run {
        let _ = a.secret.load()?;
        eprintln!(
            "dry run: the measurement flag is not set (a keyed run sets it here with cap {} mW PEP and drive cap {})",
            a.power_limit_mw.unwrap_or(0),
            a.drive_cap.unwrap_or(0)
        );
    } else if a.measurement {
        let (cap, drive_cap) = (a.power_limit_mw.unwrap_or(0), a.drive_cap.unwrap_or(0));
        let secret = a.secret.load()?;
        let mut c = Client::on_port(policy.local_port).map_err(|e| (exit::ERROR, format!("cannot open a UDP socket: {e}")))?;
        c.policy = policy;
        let (in_force, drive_in_force) = g7250ctl::measurement::set(&mut c, radio.addr(7251), &secret, cap, drive_cap).map_err(|e| (e.exit_code(), format!("--measurement: {e}")))?;
        eprintln!("measurement flag set, cap in force {in_force} mW PEP, drive cap in force {drive_in_force} (0105); the session end clears it");
        if let Some(d) = a.drives.iter().find(|d| **d > drive_in_force) {
            // No session follows, so no session end would clear the flag: clear it here.
            let cleared = g7250ctl::measurement::set(&mut c, radio.addr(7251), &secret, 0, 0).map(|_| "the flag is cleared again".to_string()).unwrap_or_else(|e| format!("clearing the flag failed ({e}): clear it with measure flag --clear"));
            return Err((exit::STATUS, format!("drive {d} is above the drive cap in force ({drive_in_force}): it would be keyed at the cap (0105 item 4); {cleared}")));
        }
        flag_set = true;
    }
    let sock = transport::bind(policy.local_port).map_err(|e| (exit::ERROR, format!("cannot open a UDP socket: {e}")))?;
    let mut s = target.session(sock)?;
    s.tx_ranges = bands.iter().map(|b| (b.start_hz, b.stop_hz)).collect();
    s.start(Setup { hw_timer: true, ddc0_rate: None, ddc0_hz: 0 }).map_err(io)?;
    // Session limits before the arm (B8, Table B8-2): TX time just above one key, and the power.
    let mut limits = vec![(regs::LIMIT_TX_TIME, a.key_ms as u32 + 500)];
    if let Some(p) = a.power_limit_mw {
        limits.push((regs::LIMIT_FWD_POWER, p));
    }
    // Each limit is written as the owner and its answer read (B8.4): the value in force, and a
    // WRITE_STATUS reject such as LOOSER_LIMIT. A keyed sweep arms only with every limit in force
    // as asked; a dry run shows the outcome and goes on.
    for (r, v) in &limits {
        let ans = s.write_answered(*r, *v, Duration::from_secs(1)).map_err(io)?;
        match regs::write_outcome(*r, *v, &ans, &|_| None) {
            Ok(line) => eprintln!("{line}"),
            Err((code, why)) if a.key => {
                let _ = s.stop();
                return Err((code, format!("--key refused: {why}; the arm follows only a limit in force as asked")));
            }
            Err((_, why)) => eprintln!("{why} (a dry run: going on, nothing is keyed)"),
        }
    }
    let arm = s.arm(a.mode_class, Duration::from_secs(1)).map_err(io)?;
    eprintln!("arm: {}", regs::describe(regs::TX_ARM_STATE, arm.state));
    // --dry-run: the arm's outcome is shown, and no permit is asked for, so nothing keys.
    let keyed = a.key && !a.dry_run;
    let granted = if a.measurement { KeyPermit::grant_measurement(keyed, flag_set, &arm) } else { KeyPermit::grant(keyed, calibrated, &arm) };
    let permit = match granted {
        Ok(p) => Some(p),
        Err(_) if !keyed => None,
        Err(e) => {
            let _ = s.disarm();
            return Err((exit::STATUS, format!("--key refused: {e}")));
        }
    };
    let plan = pwr::Plan {
        steps: &steps,
        key_for: Duration::from_millis(a.key_ms).min(if a.amplitude == 0.0 { session::MAX_ZERO_IQ_KEY } else { session::MAX_KEY }),
        amplitude: a.amplitude,
        window: Duration::from_secs_f64(a.window.max(0.05)),
        rest: Duration::from_secs_f64(a.rest.max(0.0)),
        section: if a.dry_run { "dry" } else { section },
        load_ohm: a.load_ohm,
        bands: &bands,
        power_limit_mw: a.power_limit_mw,
        signal: a.two_tone.map_or(g7250ctl::p2::packets::Signal::Cw, |spacing_hz| g7250ctl::p2::packets::Signal::TwoTone { spacing_hz }),
        fwd_check,
    };
    let mut say = |m: &str| {
        eprint!("{m}");
        let _ = std::io::stderr().flush();
    };
    let mut words = if permit.is_some() {
        let wp = pwr::words_path(a.out);
        let mut w = OpenOptions::new().write(true).create_new(true).open(&wp).map_err(|e| (exit::USAGE, format!("{}: {e}", wp.display())))?;
        writeln!(w, "{}", pwr::WORD_COLUMNS.join(",")).map_err(|e| (exit::ERROR, e.to_string()))?;
        Some(w)
    } else {
        None
    };
    let r = pwr::run(&mut s, &plan, permit.as_ref(), lines.as_ref(), &mut file, words.as_mut().map(|w| w as &mut dyn Write), &mut say);
    let disarm = if arm.armed { s.disarm() } else { Ok(()) };
    let stop = s.stop();
    let sum = r.map_err(io)?;
    disarm.map_err(io)?;
    stop.map_err(io)?;
    println!(
        "{} steps written to {} ({}; {} keyed, {} skipped at the band limit)",
        sum.rows,
        a.out.display(),
        if permit.is_some() {
            "keyed"
        } else if a.dry_run {
            "dry run of the keyed sweep, nothing keyed, no flag set"
        } else {
            "dry run, nothing keyed"
        },
        sum.keyed_steps,
        sum.skipped
    );
    match sum.stopped {
        Some(why) => {
            println!("STOP: {why}");
            Err((exit::STATUS, format!("the sweep stopped: {why}")))
        }
        None => Ok(exit::OK),
    }
}

/// The point lines, from a file or the keyboard; the keyboard is read on its own thread, so
/// the session keeps its keepalive while the operator types.
fn point_lines(points: Option<&std::path::Path>) -> Result<mpsc::Receiver<String>, (u8, String)> {
    let (tx, rx) = mpsc::channel();
    match points {
        Some(p) => {
            let f = std::fs::File::open(p).map_err(|e| (exit::USAGE, format!("{}: {e}", p.display())))?;
            for l in std::io::BufReader::new(f).lines() {
                let _ = tx.send(l.map_err(|e| (exit::ERROR, e.to_string()))?);
            }
        }
        None => {
            std::thread::spawn(move || {
                for l in std::io::stdin().lock().lines() {
                    let Ok(l) = l else { break };
                    if tx.send(l).is_err() {
                        break;
                    }
                }
            });
        }
    }
    Ok(rx)
}

#[allow(clippy::too_many_arguments)]
fn rxlevel_cmd(policy: Policy, target: &Target, out: &std::path::Path, f0: u64, asked: &[u16], samples: usize, points: Option<&std::path::Path>, iq: Option<&std::path::Path>) -> Outcome {
    use g7250ctl::measure::{rate, rxlevel};
    let radio = target.radio()?;
    // The record says whether DDC0 is offered (streams bit 0) and at which rates (ddc_rates).
    let record = {
        let sock = g7250ctl::caps::socket_on(policy.local_port).map_err(|e| (exit::ERROR, format!("cannot open a UDP socket: {e}")))?;
        let mut skipped = g7250ctl::caps::Skipped::default();
        g7250ctl::caps::request(&sock, radio.addr(7250), g7250ctl::caps::INTERVAL, g7250ctl::caps::TRIES, &mut skipped).map_err(|e| (exit::NO_REPLY, e.to_string()))?
    };
    if record.get(0x0C).unwrap_or(0) & 1 == 0 {
        return Err((exit::STATUS, "DDC0 is not offered by this firmware (record streams bit 0 = 0; B6.1, P-RX-2): nothing to log".into()));
    }
    let offered = rate::offered(record.get(0x10).unwrap_or(0));
    if let Some(r) = asked.iter().find(|r| !offered.contains(r)) {
        return Err((exit::USAGE, format!("{r} ksps is not offered (ddc_rates: {offered:?})")));
    }
    let rates = if asked.is_empty() { offered } else { asked.to_vec() };
    if rates.is_empty() {
        return Err((exit::STATUS, "the record offers no DDC0 rate (ddc_rates = 0)".into()));
    }
    let lines = point_lines(points)?;
    let mut file = OpenOptions::new().write(true).create_new(true).open(out).map_err(|e| (exit::USAGE, format!("{}: {e}", out.display())))?;
    writeln!(file, "{}", rxlevel::csv_header()).map_err(|e| (exit::ERROR, e.to_string()))?;
    if let Some(d) = iq {
        std::fs::create_dir(d).map_err(|e| (exit::USAGE, format!("{}: {e} (--iq makes a new folder)", d.display())))?;
    }
    let io = |e: std::io::Error| (exit::ERROR, e.to_string());
    let sock = transport::bind(policy.local_port).map_err(|e| (exit::ERROR, format!("cannot open a UDP socket: {e}")))?;
    let mut s = target.session(sock)?;
    let rx_lost_before = s.rx_lost();
    s.start(Setup { hw_timer: true, ddc0_rate: rates.first().copied(), ddc0_hz: f0 }).map_err(io)?;
    let mut say = |m: &str| {
        eprint!("{m}");
        let _ = std::io::stderr().flush();
    };
    let plan = rxlevel::Plan { ddc0_hz: f0, rates: &rates, samples, iq_dir: iq };
    let r = rxlevel::log_points(&mut s, &lines, &plan, &mut file, &mut say);
    let stop = s.stop();
    let rows = r.map_err(|e| match e.kind() {
        std::io::ErrorKind::InvalidData => (exit::STATUS, e.to_string()),
        std::io::ErrorKind::TimedOut => (exit::NO_REPLY, e.to_string()),
        _ => (exit::ERROR, e.to_string()),
    })?;
    stop.map_err(|e| (exit::ERROR, format!("stop not sent: {e}")))?;
    for l in rxlevel::summary(&rows) {
        println!("{l}");
    }
    // The radio's count of DDC0 loss beside this host's (0130); it judges nothing.
    println!("{}", s.rx_lost_line(rx_lost_before));
    println!("{} rows written to {}", rows.len(), out.display());
    Ok(exit::OK)
}

fn supply_cmd(policy: Policy, target: &Target, out: &std::path::Path, points: Option<&std::path::Path>) -> Outcome {
    use g7250ctl::measure::psen1;
    target.radio()?;
    let lines = point_lines(points)?;
    let mut file = OpenOptions::new().write(true).create_new(true).open(out).map_err(|e| (exit::USAGE, format!("{}: {e}", out.display())))?;
    writeln!(file, "{}", psen1::SUPPLY_COLUMNS.join(",")).map_err(|e| (exit::ERROR, e.to_string()))?;
    let sock = transport::bind(policy.local_port).map_err(|e| (exit::ERROR, format!("cannot open a UDP socket: {e}")))?;
    let mut s = target.session(sock)?;
    s.start(Setup { hw_timer: true, ddc0_rate: None, ddc0_hz: 0 }).map_err(|e| (exit::ERROR, e.to_string()))?;
    let mut say = |m: &str| {
        eprint!("{m}");
        let _ = std::io::stderr().flush();
    };
    let r = psen1::log_supply(&mut s, &lines, &mut file, &mut say);
    let stop = s.stop();
    let n = r.map_err(|e| (exit::ERROR, e.to_string()))?;
    stop.map_err(|e| (exit::ERROR, format!("stop not sent: {e}")))?;
    println!("{n} supply points written to {} (source hp_status)", out.display());
    Ok(exit::OK)
}

struct Sen1Args<'a> {
    meta: &'a std::path::Path,
    supply: Option<&'a std::path::Path>,
    power: &'a [PathBuf],
    n_divisor: Option<u16>,
    coupler: Option<u8>,
    envelope_samples: bool,
    settle_ms: Option<f64>,
    out_dir: &'a std::path::Path,
}

/// The unit and its build for a data file (0.5), read from the radio: IDENTIFY for the MAC, the
/// serial and the version string, P2 discovery for fw_version and beta, READ_LOG for fw's start
/// lines. Nothing is written. A
/// serial in the meta file must match the radio's; without one on the radio, the meta file
/// gives it.
fn read_unit(policy: Policy, target: &Target, meta: &g7250ctl::measure::datafile::Meta) -> Result<g7250ctl::measure::datafile::Unit, (u8, String)> {
    use g7250_proto::mgmt::payload::Identify;
    let radio = target.radio()?;
    let mut c = Client::on_port(policy.local_port).map_err(|e| (exit::ERROR, format!("cannot open a UDP socket: {e}")))?;
    c.policy = policy;
    let id = reads::identify(&mut c, radio.addr(7251)).map_err(fail)?;
    let i = Identify::decode(&id.payload).expect("checked by reads::identify");
    let radio_serial = i.serial.map(|s| String::from_utf8_lossy(s).trim_end_matches('\0').trim().to_string()).filter(|s| !s.is_empty());
    let serial = match (&meta.serial, &radio_serial) {
        (Some(m), Some(r)) if m != r => return Err((exit::USAGE, format!("serial: the meta file says {m}, the radio {r}"))),
        (Some(s), _) | (None, Some(s)) => s.clone(),
        (None, None) => return Err((exit::USAGE, "serial: the radio reports none; give serial = LABEL in the meta file".into())),
    };
    let version_string = format!("{}.{}.{}", i.running.major, i.running.minor, i.running.build);
    let mac = i.mac.iter().map(|b| format!("{b:02x}")).collect::<String>();
    // fw's start lines since the last start (spec bb2b5d7a); a log not read gives none.
    let mut entries = Vec::new();
    let read = reads::read_log(&mut c, radio.addr(7251), 0, &mut |ev| {
        if let reads::LogEvent::Entry(e) = ev {
            entries.push((e.seq, e.text));
        }
    });
    let start_lines = if read.is_ok() { g7250ctl::preflight::start_line_texts(&entries) } else { Vec::new() };
    drop(c);
    let disc = radio.addr(1024);
    let found = g7250ctl::discover::p2_all_on(policy.local_port, &[disc], disc.port(), Duration::from_secs(1), policy.interval, policy.retransmits).map_err(|e| (exit::ERROR, e.to_string()))?;
    let reply = found.first().ok_or((exit::NO_REPLY, "no P2 discovery reply (fw_version and beta of the build)".to_string()))?.reply;
    Ok(g7250ctl::measure::datafile::Unit { mac, serial, fw_version: reply.fw_code, beta: reply.beta, version_string, start_lines })
}

/// Write a data file into `dir`, never over an existing one; print the checks and the verdict.
fn write_data_file(f: &g7250ctl::measure::datafile::File, dir: &std::path::Path) -> Result<std::path::PathBuf, (u8, String)> {
    let path = dir.join(f.name());
    // The folder is made if needed (the RUNBOOK writes a run again into a folder of its own).
    std::fs::create_dir_all(dir).map_err(|e| (exit::USAGE, format!("{}: {e}", dir.display())))?;
    let mut out = OpenOptions::new().write(true).create_new(true).open(&path).map_err(|e| {
        let why = if e.kind() == std::io::ErrorKind::AlreadyExists { " (a data file is never overwritten; the name is the run's start, so a run written again goes into another --out-dir)" } else { "" };
        (exit::USAGE, format!("{}: {e}{why}", path.display()))
    })?;
    out.write_all(f.json().as_bytes()).and_then(|_| out.sync_all()).map_err(|e| (exit::ERROR, format!("{}: {e}", path.display())))?;
    for ch in f.checks {
        println!("{:<12} {:<4} {}", ch.id, if ch.pass { "pass" } else { "FAIL" }, ch.detail);
    }
    println!("{} written: verdict {}", path.display(), if f.verdict() { "pass" } else { "fail" });
    Ok(path)
}

fn sen1_file_cmd(policy: Policy, target: &Target, a: &Sen1Args) -> Outcome {
    use g7250ctl::measure::datafile::{self, File};
    use g7250ctl::measure::psen1::{self, Fixed};
    let read = |p: &std::path::Path| std::fs::read_to_string(p).map_err(|e| (exit::USAGE, format!("{}: {e}", p.display())));
    let meta = datafile::parse_meta(&read(a.meta)?).map_err(|e| (exit::USAGE, format!("{}: {e}", a.meta.display())))?;
    let csv = |p: Option<&std::path::Path>| -> Result<Option<datafile::Csv>, (u8, String)> {
        p.map(|p| datafile::parse_csv(&read(p)?).map_err(|e| (exit::USAGE, format!("{}: {e}", p.display())))).transpose()
    };
    let supply = csv(a.supply)?;
    let mut power: Option<datafile::Csv> = None;
    for p in a.power {
        let mut c = csv(Some(p))?.expect("given");
        resettled(&mut c, p, a.settle_ms)?;
        match &mut power {
            None => power = Some(c),
            Some(all) if all.header == c.header => all.rows.extend(c.rows),
            Some(_) => return Err((exit::USAGE, format!("{}: its columns differ from the first --power file", p.display()))),
        }
    }
    if supply.is_none() && power.is_none() {
        return Err((exit::USAGE, "give --supply, --power or both".into()));
    }
    for (c, cols, what) in [(&supply, &psen1::SUPPLY_COLUMNS[..], "--supply"), (&power, &psen1::POWER_COLUMNS[..], "--power")] {
        if let Some(c) = c
            && let Some(m) = cols.iter().find(|k| c.col(k).is_none())
        {
            return Err((exit::USAGE, format!("{what}: no column {m}")));
        }
    }

    // The unit, its build and tx_band_count, read from the radio; nothing is written.
    let unit = read_unit(policy, target, &meta)?;
    let radio = target.radio()?;
    let record = {
        let sock = g7250ctl::caps::socket_on(policy.local_port).map_err(|e| (exit::ERROR, format!("cannot open a UDP socket: {e}")))?;
        g7250ctl::caps::request(&sock, radio.addr(7250), g7250ctl::caps::INTERVAL, g7250ctl::caps::TRIES, &mut g7250ctl::caps::Skipped::default()).map_err(|e| (exit::NO_REPLY, e.to_string()))?
    };
    let fx = Fixed { n_divisor: a.n_divisor, coupler: a.coupler, envelope_samples: a.envelope_samples, tx_band_count: record.get(0x21).unwrap_or(0) as usize, zero_w: pwr::bands(record.registers()).iter().enumerate().filter(|(_, b)| b.max_mw == 0).map(|(i, _)| i).collect() };

    let d = psen1::derive(supply.as_ref(), power.as_ref(), &fx);
    let mut readings = Vec::new();
    if let Some(s) = &supply {
        readings.extend(datafile::readings(s, &d.used_supply));
    }
    if let Some(p) = &power {
        readings.extend(datafile::readings(p, &d.used_power));
    }
    let start = [&supply, &power]
        .into_iter()
        .flatten()
        .flat_map(|c| (0..c.rows.len()).filter_map(|r| c.num(r, "unix_time")))
        .reduce(f64::min)
        .ok_or((exit::USAGE, "no row with a unix_time".to_string()))? as u64;
    let encoded = d.value.encode();
    let f = File { parameter: psen1::PARAMETER, kind: "unit", section: "2", unit: &unit, start, meta: &meta, source: datafile::SOURCE_HP_STATUS, readings: &readings, value: d.value.json(), checks: &d.checks, encoded: Some(&encoded) };
    write_data_file(&f, a.out_dir)?;
    if f.verdict() {
        let hex: String = encoded.iter().map(|b| format!("{b:02x}")).collect();
        println!("to store it (a radio session step, with ON8ST's go): g7250ctl calibration add ADDR --secret-file F --entry {}={hex} --source \"{}\" --backup FILE", psen1::PARAMETER, f.name());
        if let Some(n) = g7250ctl::calset::effect_note(psen1::PARAMETER) {
            println!("{n}");
        }
        Ok(exit::OK)
    } else {
        Err((exit::STATUS, "P-SEN-1: a check failed; the file holds no encoded value".into()))
    }
}

/// A usage error that names its file.
fn at(p: &std::path::Path) -> impl Fn(String) -> (u8, String) + '_ {
    move |e| (exit::USAGE, format!("{}: {e}", p.display()))
}

/// `measure rx1-file`: files are meta, params, capture, run 1, run 2.
fn rx1_file_cmd(policy: Policy, target: &Target, files: &[&PathBuf; 5], out_dir: &std::path::Path) -> Outcome {
    use g7250ctl::measure::datafile::{self, File};
    use g7250ctl::measure::rx1;
    let read = |p: &std::path::Path| std::fs::read_to_string(p).map_err(|e| (exit::USAGE, format!("{}: {e}", p.display())));
    let [meta_p, params_p, capture_p, run1_p, run2_p] = *files;
    let meta = datafile::parse_meta(&read(meta_p)?).map_err(at(meta_p))?;
    let params = rx::parse_params(&read(params_p)?).map_err(at(params_p))?;
    let capture = datafile::parse_csv(&read(capture_p)?).map_err(at(capture_p))?;
    if let Some(m) = rx1::CAPTURE_COLUMNS.iter().find(|k| capture.col(k).is_none()) {
        return Err((exit::USAGE, format!("{}: no column {m}", capture_p.display())));
    }
    let frames = rx1::frames(&capture).map_err(at(capture_p))?;
    let runs = [rx1::parse_run(&read(run1_p)?).map_err(at(run1_p))?, rx1::parse_run(&read(run2_p)?).map_err(at(run2_p))?];
    let unit = read_unit(policy, target, &meta)?;
    let d = rx1::derive(&frames, capture.rows.len(), &params, &runs);
    let mut readings = datafile::readings(&capture, &d.used);
    let rc = rx1::runs_csv(&runs);
    readings.extend(datafile::readings(&rc, &vec![true; rc.rows.len()]));
    let start = (0..capture.rows.len()).filter_map(|r| capture.num(r, "capture_time")).reduce(f64::min).ok_or((exit::USAGE, "no capture row with a capture_time".to_string()))? as u64;
    let encoded = rx::encode(&params);
    let f = File { parameter: rx1::PARAMETER, kind: "unit", section: "1", unit: &unit, start, meta: &meta, source: datafile::SOURCE_HP_STATUS, readings: &readings, value: rx1::value_json(&params), checks: &d.checks, encoded: Some(&encoded) };
    write_data_file(&f, out_dir)?;
    if f.verdict() {
        let hex: String = encoded.iter().map(|b| format!("{b:02x}")).collect();
        println!("the candidate passed 1.1 and 1.2; it is stored by measure rx --keep on a passing run, or: g7250ctl calibration add ADDR --secret-file F --entry {}={hex} --source \"{}\" --backup FILE", rx1::PARAMETER, f.name());
        Ok(exit::OK)
    } else {
        Err((exit::STATUS, "P-RX-2: a check failed; the file holds no encoded value".into()))
    }
}

/// With a settle time, re-derive a sweep CSV's raw columns from its words file.
fn resettled(c: &mut g7250ctl::measure::datafile::Csv, p: &std::path::Path, settle_ms: Option<f64>) -> Result<(), (u8, String)> {
    let Some(ms) = settle_ms else { return Ok(()) };
    if !(0.0..=2000.0).contains(&ms) {
        return Err((exit::USAGE, format!("--settle-ms {ms}: 0 to 2000")));
    }
    let wp = pwr::words_path(p);
    let text = std::fs::read_to_string(&wp).map_err(|e| (exit::USAGE, format!("{}: {e} (--settle-ms needs the words file the keyed sweep wrote)", wp.display())))?;
    let words = g7250ctl::measure::datafile::parse_csv(&text).map_err(at(&wp))?;
    let n = pwr::resettle(c, &words, ms).map_err(at(&wp))?;
    eprintln!("{}: {n} steps re-derived with a settle of {ms} ms", p.display());
    Ok(())
}

/// The record's bands, read from the capability record (read only).
fn record_bands(policy: Policy, target: &Target) -> Result<Vec<g7250ctl::measure::rfpath::Band>, (u8, String)> {
    let radio = target.radio()?;
    let sock = g7250ctl::caps::socket_on(policy.local_port).map_err(|e| (exit::ERROR, format!("cannot open a UDP socket: {e}")))?;
    let record = g7250ctl::caps::request(&sock, radio.addr(7250), g7250ctl::caps::INTERVAL, g7250ctl::caps::TRIES, &mut g7250ctl::caps::Skipped::default()).map_err(|e| (exit::NO_REPLY, e.to_string()))?;
    Ok(pwr::bands(record.registers()).iter().map(|b| g7250ctl::measure::rfpath::Band { start_hz: b.start_hz, stop_hz: b.stop_hz }).collect())
}

/// One CSV field, quoted when it needs to be.
fn csv_field(v: &str) -> String {
    if v.contains([',', '"', '\n']) { format!("\"{}\"", v.replace('"', "\"\"")) } else { v.to_string() }
}

/// The rows file for adding to: made with its header when missing; an existing one must have
/// the header of 0.7's rows.
fn rows_for_append(p: &std::path::Path) -> Result<std::fs::File, (u8, String)> {
    use g7250ctl::measure::rfpath::ROW_COLUMNS;
    let header = ROW_COLUMNS.join(",");
    match std::fs::read_to_string(p) {
        Ok(t) if t.lines().next().map(str::trim) != Some(header.as_str()) => return Err((exit::USAGE, format!("{}: its first line is not the rows header {header}", p.display()))),
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => std::fs::write(p, format!("{header}\n")).map_err(|e| (exit::USAGE, format!("{}: {e}", p.display())))?,
        Err(e) => return Err((exit::USAGE, format!("{}: {e}", p.display()))),
    }
    OpenOptions::new().append(true).open(p).map_err(|e| (exit::USAGE, format!("{}: {e}", p.display())))
}

/// Wait for the operator's next line, sending the test state again every REFRESH so that the
/// radio's 2 s return to safe levels does not end it (0125). None at the end of input.
fn line_holding(lines: &mpsc::Receiver<String>, hold: &mut dyn FnMut() -> Result<u64, g7250ctl::rfpathtest::Error>) -> Result<Option<String>, g7250ctl::rfpathtest::Error> {
    loop {
        match lines.recv_timeout(g7250ctl::rfpathtest::REFRESH) {
            Ok(l) => return Ok(Some(l.trim().to_string())),
            Err(mpsc::RecvTimeoutError::Timeout) => {
                hold()?;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(None),
        }
    }
}

/// One rows-file line in all of ROW_COLUMNS: the fields named, the rest empty.
fn rf_row(fields: &[(&str, &str)]) -> String {
    g7250ctl::measure::rfpath::ROW_COLUMNS.iter().map(|k| fields.iter().find(|(n, _)| n == k).map(|(_, v)| csv_field(v)).unwrap_or_default()).collect::<Vec<_>>().join(",")
}

fn hex_bytes(p: &[u8]) -> String {
    p.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ")
}

/// `measure rfpath --step filter|settle|atu|send`: checks 1 and 2 and steps 5 and 6 of 0.7 with
/// RF_PATH_TEST (0125, 0127).
#[allow(clippy::too_many_arguments)]
fn rfpath_test_cmd(policy: Policy, target: &Target, secret: &SecretArg, rows_p: &std::path::Path, step: &str, only: &[usize], dry_run: bool) -> Outcome {
    use g7250ctl::measure::{datafile, rfpath};
    use g7250ctl::rfpathtest::{self, LatchAct, TestState};
    let bands = record_bands(policy, target)?;
    if let Some(b) = only.iter().find(|b| **b >= bands.len()) {
        return Err((exit::USAGE, format!("--band {b}: the record has {} tx_band entries", bands.len())));
    }
    // settle and send start from check 1's confirmed bits.
    let confirmed = || -> Result<Vec<Option<u8>>, (u8, String)> {
        let text = std::fs::read_to_string(rows_p).map_err(|e| (exit::USAGE, format!("{}: {e} ({step} needs the rows of --step filter)", rows_p.display())))?;
        Ok(rfpath::derive(&datafile::parse_csv(&text).map_err(at(rows_p))?, &bands).map_err(at(rows_p))?.value.chain_a_bit)
    };
    let none_confirmed = || (exit::STATUS, format!("{}: no band has a confirmed bit (run --step filter first)", rows_p.display()));
    // The plan: each item holds its state while the operator answers.
    enum Item {
        Filter(rfpathtest::FilterStep),
        Change(rfpathtest::Change),
        Latch(rfpathtest::LatchStep),
        Send(TestState, TestState),
    }
    let items: Vec<Item> = match step {
        "filter" => rfpathtest::filter_plan(bands.len(), only).into_iter().map(Item::Filter).collect(),
        "settle" => {
            let plan = rfpathtest::settle_plan(&confirmed()?);
            if plan.is_empty() {
                return Err(none_confirmed());
            }
            plan.into_iter().map(Item::Change).collect()
        }
        "atu" => rfpathtest::atu_plan().into_iter().map(Item::Latch).collect(),
        _ => {
            let (rx, tx) = rfpathtest::send_plan(&confirmed()?).ok_or_else(none_confirmed)?;
            vec![Item::Send(rx, tx)]
        }
    };
    // A row per item, except the clears of step 5.
    let rows_added = items.iter().filter(|i| !matches!(i, Item::Latch(l) if l.act == LatchAct::Clear)).count();
    let latch_note = "step 5 writes the ATU latches and no safe value is restored (0127): the radio refuses every arm until the next start, and DC power is removed before any keyed step";
    let to = target.radio()?.addr(7251);
    if dry_run {
        println!("dry run: RF_PATH_TEST (0x{:04x}) to {to}, nothing sent; each state renewed every {} ms while you answer", rfpathtest::CODE, rfpathtest::REFRESH.as_millis());
        if step == "atu" {
            println!("  note: {latch_note}");
        }
        for it in &items {
            match it {
                Item::Filter(f) => println!("  band {} ({}-{} Hz), bit {}: {} [{}]", f.band, bands[f.band].start_hz, bands[f.band].stop_hz, f.bit, f.state, hex_bytes(&f.state.payload())),
                Item::Change(c) => println!("  {} -> {}: {} [{}], then {} [{}]", c.from, c.to, c.before, hex_bytes(&c.before.payload()), c.after, hex_bytes(&c.after.payload())),
                Item::Latch(l) => {
                    let what = match l.act {
                        LatchAct::Reference => "reference".to_string(),
                        LatchAct::Set { latch, bit } => format!("{} bit {bit}", rfpathtest::LATCHES[latch]),
                        LatchAct::Clear => "back to 0".to_string(),
                    };
                    println!("  {what}: {} [{}]", l.state, hex_bytes(&l.state.payload()));
                }
                Item::Send(rx, tx) => println!("  SEND at receive: {rx} [{}], then at transmit: {tx} [{}]", hex_bytes(&rx.payload()), hex_bytes(&tx.payload())),
            }
        }
        println!("  end: {} [{}]", TestState::SAFE, hex_bytes(&TestState::SAFE.payload()));
        println!("dry run: {rows_added} {} would be added to {}", if rows_added == 1 { "row" } else { "rows" }, rows_p.display());
        return Ok(exit::OK);
    }
    let s = secret.load()?;
    let mut out = rows_for_append(rows_p)?;
    let mut c = Client::on_port(policy.local_port).map_err(|e| (exit::ERROR, format!("cannot open a UDP socket: {e}")))?;
    c.policy = policy;
    let (tx, lines) = mpsc::channel();
    std::thread::spawn(move || {
        for l in std::io::stdin().lock().lines() {
            let Ok(l) = l else { break };
            if tx.send(l).is_err() {
                break;
            }
        }
    });
    let fail = |e: rfpathtest::Error| (e.exit_code(), e.to_string());
    if step == "atu" {
        println!("note: {latch_note}");
    }
    let mut added = 0;
    let mut run = |c: &mut Client, out: &mut std::fs::File| -> Result<bool, (u8, String)> {
        // Ask until the answer is one `ok` takes; None on q or the end of input.
        let ask = |c: &mut Client, state: TestState, ok: &dyn Fn(&str) -> bool, hint: &str| -> Result<Option<String>, (u8, String)> {
            loop {
                let Some(l) = line_holding(&lines, &mut || rfpathtest::send(c, to, &s, state)).map_err(fail)? else { return Ok(None) };
                if l == "q" {
                    return Ok(None);
                }
                if ok(&l) {
                    return Ok(Some(l));
                }
                println!("  {l:?}: {hint}");
            }
        };
        let any = |_: &str| true;
        let whole = |l: &str| l.is_empty() || l.parse::<u64>().is_ok();
        for it in &items {
            let row = match it {
                Item::Filter(f) => {
                    let up = rfpathtest::send(c, to, &s, f.state).map_err(fail)?;
                    println!("band {} ({}-{} Hz), bit {}: {} at uptime {up} us", f.band, bands[f.band].start_hz, bands[f.band].stop_hz, f.bit, f.state);
                    println!("  relay heard (its name; empty: none; q: stop)?");
                    let Some(relay) = ask(c, f.state, &any, "")? else { return Ok(false) };
                    let mut edge = String::new();
                    if !relay.is_empty() {
                        println!("  sweep the generator: edge_hz, 3 dB below the passband level (whole Hz; empty: none)?");
                        let Some(e) = ask(c, f.state, &whole, "whole Hz, or empty")? else { return Ok(false) };
                        edge = e;
                    }
                    rf_row(&[("check", "0.7-1"), ("band_index", &f.band.to_string()), ("bit", &f.bit.to_string()), ("relay_clicked", &relay), ("edge_hz", &edge)])
                }
                Item::Change(ch) => {
                    let up0 = rfpathtest::send(c, to, &s, ch.before).map_err(fail)?;
                    println!("{} -> {}: {} at uptime {up0} us. Arm the scope, then Enter to switch (q: stop)", ch.from, ch.to, ch.before);
                    let Some(_) = ask(c, ch.before, &any, "")? else { return Ok(false) };
                    let up1 = rfpathtest::send(c, to, &s, ch.after).map_err(fail)?;
                    println!("  {} at uptime {up1} us ({} us after the previous state). settle_us from the command to a stable contact (whole us; empty: skip)?", ch.after, up1.saturating_sub(up0));
                    let Some(us) = ask(c, ch.after, &|l: &str| l.is_empty() || l.parse::<u32>().is_ok(), "whole us, or empty")? else { return Ok(false) };
                    if us.is_empty() {
                        continue;
                    }
                    rf_row(&[("check", "0.7-2"), ("from", &ch.from), ("to", &ch.to), ("settle_us", &us)])
                }
                Item::Latch(l) => {
                    let up = rfpathtest::send(c, to, &s, l.state).map_err(fail)?;
                    match l.act {
                        LatchAct::Reference => {
                            println!("reference, all latches 0: {} at uptime {up} us", l.state);
                            println!("  relays that changed at it, the power-on state (their names; empty: none; q: stop)?");
                            let Some(relay) = ask(c, l.state, &any, "")? else { return Ok(false) };
                            rf_row(&[("check", "0.7-4"), ("relay_clicked", &relay), ("latch", rfpath::REFERENCE)])
                        }
                        LatchAct::Clear => {
                            println!("  back to 0: {} at uptime {up} us", l.state);
                            continue;
                        }
                        LatchAct::Set { latch, bit } => {
                            let name = rfpathtest::LATCHES[latch];
                            println!("{name} bit {bit}: {} at uptime {up} us", l.state);
                            println!("  relay heard (its name; empty: none; q: stop)?");
                            let Some(relay) = ask(c, l.state, &any, "")? else { return Ok(false) };
                            let mut port = String::new();
                            if latch == 0 && rfpath::ANTENNA_BITS.contains(&bit) {
                                println!("  antenna port connected (ohmmeter, or the generator through the receive path): ANT1, ANT2 or none?");
                                let Some(p) = ask(c, l.state, &|p: &str| rfpath::PORTS.contains(&p), "ANT1, ANT2 or none")? else { return Ok(false) };
                                port = p;
                            }
                            rf_row(&[("check", "0.7-4"), ("bit", &bit.to_string()), ("relay_clicked", &relay), ("latch", name), ("antenna_port", &port)])
                        }
                    }
                }
                Item::Send(rx, txs) => {
                    println!("SEND (0127): a passive probe of 1 MOhm or more on the rear SEND contact against the chassis, nothing else connected; TUNER and ALC free");
                    let mut mv = Vec::new();
                    for (st, what) in [(*rx, "receive"), (*txs, "transmit")] {
                        let up = rfpathtest::send(c, to, &s, st).map_err(fail)?;
                        println!("  T/R {what}: {st} at uptime {up} us. SEND level (whole mV; empty: not read; q: stop)?");
                        let Some(v) = ask(c, st, &whole, "whole mV, or empty")? else { return Ok(false) };
                        mv.push(v);
                    }
                    println!("  a pull-up used for this reading (true or false; at least 10 kOhm to at most 5 V, only when the passive reading showed no change)?");
                    let Some(pull) = ask(c, *txs, &|p: &str| p == "true" || p == "false", "true or false")? else { return Ok(false) };
                    let mut note = String::new();
                    if pull == "true" {
                        println!("  the pull-up's resistor and voltage (for note)?");
                        let Some(n) = ask(c, *txs, &any, "")? else { return Ok(false) };
                        note = n;
                    }
                    println!("  the T/R line SEND follows (PF4, PF6, PC7, PH11; empty: none found)?");
                    let Some(line) = ask(c, *txs, &|p: &str| p.is_empty() || rfpath::SEND_LINES.contains(&p), "PF4, PF6, PC7, PH11, or empty")? else { return Ok(false) };
                    rf_row(&[("check", "0.7-5"), ("send_line", &line), ("send_mv_rx", &mv[0]), ("send_mv_tx", &mv[1]), ("pull_up", &pull), ("note", &note)])
                }
            };
            writeln!(out, "{row}").and_then(|_| out.sync_all()).map_err(|e| (exit::ERROR, format!("{}: {e}", rows_p.display())))?;
            added += 1;
        }
        Ok(true)
    };
    let r = run(&mut c, &mut out);
    // Always end with frame 0, T/R 0 in the 2-byte form (0125); a 5-byte command never ends the
    // test state (c54361ab). The radio returns to safe levels within 2 s anyway.
    let end = rfpathtest::send(&mut c, to, &s, TestState::SAFE);
    // Then release the write session the authenticated test states opened (A1.10): held, every
    // write from another host or port, the next step's command included, gets 35 for 60 s. The
    // test state has ended, so this request ends nothing that is still wanted.
    let released = writes::end_session(&mut c, to, &s);
    println!("{added} {} added to {}; ended with {}", if added == 1 { "row" } else { "rows" }, rows_p.display(), TestState::SAFE);
    if let Err(e) = &released {
        println!("note: END_WRITE_SESSION failed ({e}): another host's or another port's write gets 35 until the radio ends the session, 60 s after this run's last request (A1.10)");
    }
    if step == "atu" {
        println!("note: {latch_note}");
    }
    let done = r?;
    end.map_err(fail)?;
    if !done {
        println!("stopped before the end of the plan");
    }
    Ok(exit::OK)
}

struct RfpathArgs<'a> {
    meta: &'a std::path::Path,
    rows: &'a std::path::Path,
    method: &'a str,
    out_dir: &'a std::path::Path,
    dry_run: bool,
}

/// `measure rfpath --step record`: the 0.7 data file. The start is the time the command runs (0.7's checks are
/// typed in, with no logged time of their own).
fn rfpath_cmd(policy: Policy, target: &Target, a: &RfpathArgs) -> Outcome {
    use g7250ctl::measure::datafile::{self, File};
    use g7250ctl::measure::rfpath;
    let read = |p: &std::path::Path| std::fs::read_to_string(p).map_err(|e| (exit::USAGE, format!("{}: {e}", p.display())));
    let meta = datafile::parse_meta(&read(a.meta)?).map_err(at(a.meta))?;
    let rows = datafile::parse_csv(&read(a.rows)?).map_err(at(a.rows))?;
    let unit = read_unit(policy, target, &meta)?;
    let bands = record_bands(policy, target)?;
    let d = rfpath::derive(&rows, &bands).map_err(at(a.rows))?;
    let start = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|t| t.as_secs()).unwrap_or(0);
    let f = File { parameter: rfpath::PARAMETER, kind: "board", section: rfpath::SECTION, unit: &unit, start, meta: &meta, source: "", readings: &d.readings, value: d.value.json(), checks: &d.checks, encoded: None };
    let encoded = d.value.encoded().filter(|_| d.verdict());
    if a.dry_run {
        for ch in f.checks {
            println!("{:<12} {:<4} {}", ch.id, if ch.pass { "pass" } else { "FAIL" }, ch.detail);
        }
        println!("dry run: {} not written (verdict {}); value {}", a.out_dir.join(f.name()).display(), if d.verdict() { "pass" } else { "fail" }, d.value.json());
    } else {
        let path = a.out_dir.join(f.name());
        std::fs::create_dir_all(a.out_dir).map_err(|e| (exit::USAGE, format!("{}: {e}", a.out_dir.display())))?;
        let mut out = OpenOptions::new().write(true).create_new(true).open(&path).map_err(|e| {
            let why = if e.kind() == std::io::ErrorKind::AlreadyExists { " (a data file is never overwritten; the name is the run's start, so a run written again goes into another --out-dir)" } else { "" };
            (exit::USAGE, format!("{}: {e}{why}", path.display()))
        })?;
        let text = rfpath::json(&f.json(), a.method, encoded.as_ref().map(|e| &e[..]));
        out.write_all(text.as_bytes()).and_then(|_| out.sync_all()).map_err(|e| (exit::ERROR, format!("{}: {e}", path.display())))?;
        for ch in f.checks {
            println!("{:<12} {:<4} {}", ch.id, if ch.pass { "pass" } else { "FAIL" }, ch.detail);
        }
        println!("{} written: verdict {}", path.display(), if d.verdict() { "pass" } else { "fail" });
    }
    match encoded {
        Some(e) => {
            println!("P-RF-path is a board value (0123): nothing is written to the radio. For fw's measurement build: P-RF-2 {}, P-RF-3 {}, chain A bit per band {}", rfpath::hex(&e[0].1), rfpath::hex(&e[1].1), d.value.json());
            Ok(exit::OK)
        }
        None => Err((exit::STATUS, "P-RF-path: a check failed; see the checks (0.7: a guard time not above 0 is a stop of the day)".into())),
    }
}

#[allow(clippy::too_many_arguments)]
fn sen2_file_cmd(policy: Policy, target: &Target, meta_p: &std::path::Path, log_p: &std::path::Path, sensors_p: &std::path::Path, out_dir: &std::path::Path) -> Outcome {
    use g7250ctl::measure::datafile::{self, File};
    use g7250ctl::measure::{psen2, sensorlog};
    let read = |p: &std::path::Path| std::fs::read_to_string(p).map_err(|e| (exit::USAGE, format!("{}: {e}", p.display())));
    let meta = datafile::parse_meta(&read(meta_p)?).map_err(at(meta_p))?;
    let log = datafile::parse_csv(&read(log_p)?).map_err(at(log_p))?;
    if let Some(m) = sensorlog::COLUMNS[..sensorlog::NEEDED].iter().find(|k| log.col(k).is_none()) {
        return Err((exit::USAGE, format!("{}: no column {m} (a measure sensors-log file is needed)", log_p.display())));
    }
    let sensors = datafile::parse_csv(&read(sensors_p)?).map_err(at(sensors_p))?;
    if let Some(m) = psen2::SENSOR_COLUMNS.iter().find(|k| sensors.col(k).is_none()) {
        return Err((exit::USAGE, format!("{}: no column {m} (columns: {})", sensors_p.display(), psen2::SENSOR_COLUMNS.join(","))));
    }
    let unit = read_unit(policy, target, &meta)?;
    let d = psen2::derive(&log, &sensors);
    let mut readings = datafile::readings(&log, &d.used_log);
    readings.extend(datafile::readings(&sensors, &d.used_sensors));
    let start = (0..log.rows.len())
        .filter(|&r| d.used_log[r])
        .filter_map(|r| log.num(r, "unix_time"))
        .reduce(f64::min)
        .ok_or((exit::STATUS, format!("no step 1 rows (label {}) in {}", psen2::STEP1, log_p.display())))? as u64;
    let f = File {
        parameter: psen2::PARAMETER,
        kind: "board",
        section: "3",
        unit: &unit,
        start,
        meta: &meta,
        source: datafile::SOURCE_SENSORS_RAW,
        readings: &readings,
        value: psen2::value_json(&d.entries),
        checks: &d.checks,
        encoded: None,
    };
    write_data_file(&f, out_dir)?;
    if f.verdict() {
        let hex: String = psen2::encode(&d.entries).iter().map(|b| format!("{b:02x}")).collect();
        println!("P-SEN-2 is a board value (0094 (b)): nothing is written to the radio. Its Table P-1 bytes, for the spec change: {hex}");
        Ok(exit::OK)
    } else {
        Err((exit::STATUS, "P-SEN-2: a check failed; see the file's checks".into()))
    }
}

struct Sen3Args<'a> {
    meta: &'a std::path::Path,
    log: &'a std::path::Path,
    leakage: &'a std::path::Path,
    unkeys: &'a std::path::Path,
    psen1: &'a std::path::Path,
    psen2: &'a std::path::Path,
    p_rf_off_mw: Option<u32>,
    kind: &'a str,
    out_dir: &'a std::path::Path,
}

fn sen3_file_cmd(policy: Policy, target: &Target, a: &Sen3Args) -> Outcome {
    use g7250ctl::measure::datafile::{self, File};
    use g7250ctl::measure::{psen3, sensorlog};
    let read = |p: &std::path::Path| std::fs::read_to_string(p).map_err(|e| (exit::USAGE, format!("{}: {e}", p.display())));
    let meta = datafile::parse_meta(&read(a.meta)?).map_err(at(a.meta))?;
    let csv = |p: &std::path::Path, cols: &[&str]| -> Result<datafile::Csv, (u8, String)> {
        let c = datafile::parse_csv(&read(p)?).map_err(at(p))?;
        match cols.iter().find(|k| c.col(k).is_none()) {
            Some(m) => Err((exit::USAGE, format!("{}: no column {m} (columns: {})", p.display(), cols.join(",")))),
            None => Ok(c),
        }
    };
    let log = csv(a.log, &sensorlog::COLUMNS[..sensorlog::NEEDED])?;
    let leakage = csv(a.leakage, &psen3::LEAKAGE_COLUMNS)?;
    let unkeys = csv(a.unkeys, &psen3::UNKEY_COLUMNS)?;
    let json = |p: &std::path::Path| -> Result<g7250ctl::json::Value, (u8, String)> { g7250ctl::json::parse(&read(p)?).map_err(at(p)) };
    let (p1, p2) = (json(a.psen1)?, json(a.psen2)?);
    let unit = read_unit(policy, target, &meta)?;
    let radio = target.radio()?;
    let record = {
        let sock = g7250ctl::caps::socket_on(policy.local_port).map_err(|e| (exit::ERROR, format!("cannot open a UDP socket: {e}")))?;
        g7250ctl::caps::request(&sock, radio.addr(7250), g7250ctl::caps::INTERVAL, g7250ctl::caps::TRIES, &mut g7250ctl::caps::Skipped::default()).map_err(|e| (exit::NO_REPLY, e.to_string()))?
    };
    let d = psen3::derive(&psen3::Inputs {
        log: &log,
        leakage: &leakage,
        unkeys: &unkeys,
        law: psen3::Law::from_file(&p1),
        read_period_us: psen3::read_period_us(&p2),
        p_rf_off_mw: a.p_rf_off_mw,
        tx_band_count: pwr::bands(record.registers()).len(),
        zero_w: pwr::bands(record.registers()).iter().enumerate().filter(|(_, b)| b.max_mw == 0).map(|(i, _)| i).collect(),
    });
    let mut readings = datafile::readings(&d.leakage, &d.used_leakage);
    readings.extend(datafile::readings(&unkeys, &d.used_unkeys));
    readings.extend(datafile::readings(&log, &d.used_log));
    let start = (0..log.rows.len())
        .filter(|&r| d.used_log[r])
        .filter_map(|r| log.num(r, "unix_time"))
        .reduce(f64::min)
        .ok_or((exit::STATUS, format!("no forward words (labels 4.1-B, 4.2, 4.3) in {}", a.log.display())))? as u64;
    let encoded = d.value.encode();
    let unit_kind = a.kind == "unit";
    let f = File {
        parameter: psen3::PARAMETER,
        kind: a.kind,
        section: "4",
        unit: &unit,
        start,
        meta: &meta,
        source: datafile::SOURCE_SENSORS_RAW,
        readings: &readings,
        value: d.value.json(),
        checks: &d.checks,
        encoded: unit_kind.then_some(&encoded[..]),
    };
    write_data_file(&f, a.out_dir)?;
    if !f.verdict() {
        return Err((exit::STATUS, "P-SEN-3: a check failed or is open; see the file's checks".into()));
    }
    let hex: String = encoded.iter().map(|b| format!("{b:02x}")).collect();
    if unit_kind {
        println!("to store it (a radio session step, with ON8ST's go): g7250ctl calibration add ADDR --secret-file F --entry {}={hex} --source \"{}\" --backup FILE", psen3::PARAMETER, f.name());
    } else {
        println!("P-SEN-3 as a board value (0094): nothing is written to the radio. Its Table P-1 bytes, for the spec change: {hex}");
    }
    Ok(exit::OK)
}

/// `measure pwr2-file`: P-PWR-2 (5). The start is the time the command runs: the readings are
/// typed in, with no logged time of their own.
fn pwr2_file_cmd(policy: Policy, target: &Target, meta_p: &std::path::Path, rows_p: &std::path::Path, out_dir: &std::path::Path) -> Outcome {
    use g7250ctl::measure::datafile::{self, File};
    use g7250ctl::measure::{pwr2, rfpath};
    let read = |p: &std::path::Path| std::fs::read_to_string(p).map_err(|e| (exit::USAGE, format!("{}: {e}", p.display())));
    let meta = datafile::parse_meta(&read(meta_p)?).map_err(at(meta_p))?;
    let rows = datafile::parse_csv(&read(rows_p)?).map_err(at(rows_p))?;
    let bands = record_bands(policy, target)?.len();
    let d = pwr2::derive(&rows, bands).map_err(at(rows_p))?;
    let unit = read_unit(policy, target, &meta)?;
    let readings = datafile::readings(&rows, &d.used);
    let start = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|t| t.as_secs()).unwrap_or(0);
    let f = File {
        parameter: pwr2::PARAMETER,
        kind: "board",
        section: pwr2::SECTION,
        unit: &unit,
        start,
        meta: &meta,
        source: d.source.as_deref().unwrap_or(""),
        readings: &readings,
        value: d.value.json(),
        checks: &d.checks,
        encoded: None,
    };
    write_data_file(&f, out_dir)?;
    match d.value.encode().filter(|_| f.verdict()) {
        Some(b) => {
            println!("P-PWR-2 is a board value (0094 (b)): nothing is written to the radio. Its Table P-3 bytes, for the spec change: {}", rfpath::hex(&b));
            Ok(exit::OK)
        }
        None => Err((exit::STATUS, "P-PWR-2: a check failed or is open; see the file's checks".into())),
    }
}

/// `measure pwr5-file`: P-PWR-5 (6.1). The start is the time the command runs: the bench
/// readings are typed in, with no logged time of their own.
fn pwr5_file_cmd(policy: Policy, target: &Target, meta_p: &std::path::Path, rows_p: &std::path::Path, psen3_p: Option<&std::path::Path>, out_dir: &std::path::Path) -> Outcome {
    use g7250ctl::measure::datafile::{self, File};
    use g7250ctl::measure::pwr5;
    let read = |p: &std::path::Path| std::fs::read_to_string(p).map_err(|e| (exit::USAGE, format!("{}: {e}", p.display())));
    let meta = datafile::parse_meta(&read(meta_p)?).map_err(at(meta_p))?;
    let rows = datafile::parse_csv(&read(rows_p)?).map_err(at(rows_p))?;
    let psen3 = psen3_p.map(|p| g7250ctl::json::parse(&read(p)?).map_err(at(p))).transpose()?;
    let d = pwr5::derive(&rows, psen3.as_ref()).map_err(at(rows_p))?;
    let unit = read_unit(policy, target, &meta)?;
    let readings = datafile::readings(&rows, &d.used);
    let start = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|t| t.as_secs()).unwrap_or(0);
    let encoded = d.value.encode();
    let pass = d.checks.iter().all(|c| c.pass);
    let f = File {
        parameter: pwr5::PARAMETER,
        kind: "unit",
        section: pwr5::SECTION,
        unit: &unit,
        start,
        meta: &meta,
        source: d.source.as_deref().unwrap_or(""),
        readings: &readings,
        value: d.value.json(),
        checks: &d.checks,
        encoded: pass.then_some(&encoded[..]),
    };
    write_data_file(&f, out_dir)?;
    if !f.verdict() {
        return Err((exit::STATUS, "P-PWR-5: a check failed or is open; see the file's checks".into()));
    }
    let hex: String = encoded.iter().map(|b| format!("{b:02x}")).collect();
    println!("to store it (a radio session step, with ON8ST's go): g7250ctl calibration add ADDR --secret-file F --entry {}={hex} --source \"{}\" --backup FILE", pwr5::PARAMETER, f.name());
    Ok(exit::OK)
}

/// `measure rf3-file`: P-RF-3 (mode 0) from protocol 4 step 5 (0116). The start is the time the
/// command runs: the scope times are typed in, with no logged time of their own.
#[allow(clippy::too_many_arguments)]
fn rf3_file_cmd(policy: Policy, target: &Target, meta_p: &std::path::Path, decays_p: &std::path::Path, settle: (Option<&std::path::Path>, Option<u32>), psen3_p: Option<&std::path::Path>, p_rf_off_mw: Option<u32>, out_dir: &std::path::Path) -> Outcome {
    use g7250ctl::json::Value;
    use g7250ctl::measure::datafile::{self, File};
    use g7250ctl::measure::{prf3, rfpath};
    let read = |p: &std::path::Path| std::fs::read_to_string(p).map_err(|e| (exit::USAGE, format!("{}: {e}", p.display())));
    let json = |p: &std::path::Path| -> Result<Value, (u8, String)> { g7250ctl::json::parse(&read(p)?).map_err(at(p)) };
    let meta = datafile::parse_meta(&read(meta_p)?).map_err(at(meta_p))?;
    let decays = datafile::parse_csv(&read(decays_p)?).map_err(at(decays_p))?;
    // t_settle in force (0.7 or the set): the 0.7 file's, which the measurement build carries, or
    // the stored P-RF-2's as given.
    let t_settle = match settle {
        (_, Some(t)) => t,
        (Some(p), None) => {
            let rf = json(p)?;
            if rf.get("parameter").and_then(Value::str) != Some(rfpath::PARAMETER) {
                return Err((exit::USAGE, format!("{}: not a {} data file", p.display(), rfpath::PARAMETER)));
            }
            rf.get("value").and_then(|v| v.get("t_settle_us")).and_then(Value::int).and_then(|t| u32::try_from(t).ok()).ok_or((exit::USAGE, format!("{}: no value.t_settle_us", p.display())))?
        }
        (None, None) => unreachable!("clap: --rf-path or --t-settle-us"),
    };
    let p_rf_off = match (p_rf_off_mw, psen3_p) {
        (Some(p), _) => p,
        (None, Some(p)) => {
            let v = json(p)?;
            if v.get("parameter").and_then(Value::str) != Some(g7250ctl::measure::psen3::PARAMETER) || v.get("verdict").and_then(Value::str) != Some("pass") {
                return Err((exit::USAGE, format!("{}: not a P-SEN-3 data file that passed", p.display())));
            }
            v.get("value").and_then(|x| x.get("threshold_mw")).and_then(Value::int).and_then(|t| u32::try_from(t).ok()).ok_or((exit::USAGE, format!("{}: no value.threshold_mw", p.display())))?
        }
        (None, None) => unreachable!("clap: --psen3 or --p-rf-off-mw"),
    };
    let unit = read_unit(policy, target, &meta)?;
    let bands = record_bands(policy, target)?.len();
    let d = prf3::derive(&decays, bands, p_rf_off, t_settle).map_err(at(decays_p))?;
    let readings = datafile::readings(&decays, &d.used);
    let start = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|t| t.as_secs()).unwrap_or(0);
    let f = File { parameter: prf3::PARAMETER, kind: "board", section: prf3::SECTION, unit: &unit, start, meta: &meta, source: "", readings: &readings, value: d.value.json(), checks: &d.checks, encoded: None };
    write_data_file(&f, out_dir)?;
    match d.value.encode().filter(|_| f.verdict()) {
        Some(b) => {
            println!("P-RF-3 (mode 0) is a board value (0116): nothing is written to the radio. Its Table P-4 bytes, for the spec change: {}", rfpath::hex(&b));
            Ok(exit::OK)
        }
        None => Err((exit::STATUS, "P-RF-3: check 4-d failed; see the file's checks".into())),
    }
}

fn sensors_log_cmd(policy: Policy, target: &Target, out: &std::path::Path, label: &str, rate: f64, seconds: f64, append: bool) -> Outcome {
    use g7250ctl::measure::sensorlog;
    if !(0.1..=50.0).contains(&rate) {
        return Err((exit::USAGE, format!("--rate {rate}: 0.1 to 50 polls per second")));
    }
    if !(seconds > 0.0 && seconds <= 3600.0) {
        return Err((exit::USAGE, format!("--seconds {seconds}: more than 0, at most 3600")));
    }
    if label.trim().is_empty() {
        return Err((exit::USAGE, "--label: the protocol step, for example 3.1".into()));
    }
    let to = target.radio()?.addr(7251);
    let period = Duration::from_secs_f64(1.0 / rate);
    // One send per poll, waiting at most one period: a lost reply is counted, never retried, so
    // the rate holds.
    // One client, one socket for the whole run: with --local-port a second socket on the same
    // port could not be opened.
    let mut c = Client::on_port(policy.local_port).map_err(|e| (exit::ERROR, format!("cannot open a UDP socket: {e}")))?;
    c.policy = policy;
    // Protocol 4 step 1 rows carry the bias codes they were logged with (6.1-b; spec 5f440ce2),
    // from the stored set's P-PWR-5, read now with the ordinary retransmissions: nothing writes
    // the set while the run polls.
    let bias = if sensorlog::is_step1(label) {
        let set = g7250ctl::reads::get_calibration(&mut c, to).map_err(|e| (e.exit_code(), format!("{e} (the bias codes of a step 1 row come from the stored set)")))?;
        match set.entries.iter().find(|e| e.0 == "P-PWR-5") {
            Some(e) => Some(sensorlog::bias_codes(&e.1).ok_or((exit::STATUS, format!("the stored P-PWR-5 entry has {} bytes, not 6 (Table P-4)", e.1.len())))?),
            None => None,
        }
    } else {
        None
    };
    c.policy = Policy { interval: period.min(policy.interval), retransmits: 0, ..policy };
    if sensorlog::is_step1(label) {
        eprintln!("bias codes in force (P-PWR-5): {}", bias.map_or("none in the stored set".to_string(), |b| format!("ch2 {}, ch7 {}, ch8 {}", b[0], b[1], b[2])));
    }
    let mut file = if append {
        // Checked before anything is sent: the same columns, and a label not logged yet (the
        // derivations take every row of a label, so a second run under it would mix two runs).
        let text = std::fs::read_to_string(out).map_err(|e| (exit::USAGE, format!("{} (--append): {e}", out.display())))?;
        let csv = g7250ctl::measure::datafile::parse_csv(&text).map_err(|e| (exit::USAGE, format!("{}: {e}", out.display())))?;
        if text.lines().next() != Some(sensorlog::header().as_str()) {
            return Err((exit::USAGE, format!("{}: not a sensors-log file of this version (its header is not {}; a log made before the bias columns is not appended to)", out.display(), sensorlog::header())));
        }
        if (0..csv.rows.len()).any(|r| csv.text(r, "label") == Some(label)) {
            return Err((exit::USAGE, format!("{}: label \"{label}\" is in it already; log the step again into a new file, or under another label", out.display())));
        }
        let mut f = OpenOptions::new().append(true).open(out).map_err(|e| (exit::USAGE, format!("{}: {e}", out.display())))?;
        if !text.is_empty() && !text.ends_with('\n') {
            writeln!(f).map_err(|e| (exit::ERROR, e.to_string()))?;
        }
        f
    } else {
        let mut f = OpenOptions::new().write(true).create_new(true).open(out).map_err(|e| (exit::USAGE, format!("{}: {e}", out.display())))?;
        writeln!(f, "{}", sensorlog::header()).map_err(|e| (exit::ERROR, e.to_string()))?;
        f
    };
    let start = std::time::Instant::now();
    let (mut polls, mut replies, mut rows) = (0u64, 0u64, 0u64);
    while start.elapsed().as_secs_f64() < seconds {
        let due = start + period * polls as u32;
        if let Some(wait) = due.checked_duration_since(std::time::Instant::now()) {
            std::thread::sleep(wait);
        }
        polls += 1;
        let t_ms = start.elapsed().as_secs_f64() * 1000.0;
        let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
        match g7250ctl::sensors::get(&mut c, to) {
            Ok((uptime, entries)) => {
                replies += 1;
                rows += entries.len() as u64;
                file.write_all(sensorlog::rows_with_bias(unix, t_ms, label, uptime, &entries, bias).as_bytes()).map_err(|e| (exit::ERROR, e.to_string()))?;
            }
            Err(e) if e.exit_code() == exit::NO_REPLY => {}
            Err(e) => return Err((e.exit_code(), format!("{e} (after {polls} polls; {} holds what was logged)", out.display()))),
        }
    }
    eprintln!("{}: {polls} polls, {replies} replies, {rows} rows, label {label:?}", out.display());
    if replies == 0 {
        return Err((exit::NO_REPLY, format!("no reply to GET_SENSORS_RAW from {to} in {polls} polls")));
    }
    Ok(exit::OK)
}

fn pwr1_file_cmd(policy: Policy, target: &Target, meta_p: &std::path::Path, sweeps: &[PathBuf], settle_ms: Option<f64>, out_dir: &std::path::Path) -> Outcome {
    use g7250ctl::measure::datafile::{self, File};
    use g7250ctl::measure::pwr1;
    let read = |p: &std::path::Path| std::fs::read_to_string(p).map_err(|e| (exit::USAGE, format!("{}: {e}", p.display())));
    let meta = datafile::parse_meta(&read(meta_p)?).map_err(at(meta_p))?;
    let mut files = Vec::new();
    for p in sweeps {
        let mut c = datafile::parse_csv(&read(p)?).map_err(at(p))?;
        if let Some(m) = pwr::csv_header().split(',').find(|k| c.col(k).is_none()) {
            return Err((exit::USAGE, format!("{}: no column {m} (a sweep file of measure pwr c962fa8 or later is needed)", p.display())));
        }
        resettled(&mut c, p, settle_ms)?;
        files.push(c);
    }
    let unit = read_unit(policy, target, &meta)?;
    let radio = target.radio()?;
    let record = {
        let sock = g7250ctl::caps::socket_on(policy.local_port).map_err(|e| (exit::ERROR, format!("cannot open a UDP socket: {e}")))?;
        g7250ctl::caps::request(&sock, radio.addr(7250), g7250ctl::caps::INTERVAL, g7250ctl::caps::TRIES, &mut g7250ctl::caps::Skipped::default()).map_err(|e| (exit::NO_REPLY, e.to_string()))?
    };
    let bands = pwr::bands(record.registers());
    let d = pwr1::derive(&files, &bands);
    let mut readings = Vec::new();
    for (c, u) in files.iter().zip(&d.used) {
        readings.extend(datafile::readings(c, u));
    }
    let start = files
        .iter()
        .zip(&d.used)
        .flat_map(|(c, u)| (0..c.rows.len()).filter(|r| u[*r]).filter_map(|r| c.num(r, "unix_time")))
        .reduce(f64::min)
        .ok_or((exit::STATUS, "no usable 6.2 step in the sweep files (section 6.2, keyed, with a wattmeter reading)".to_string()))? as u64;
    let encoded = pwr1::encode(&d.sets);
    let f = File { parameter: pwr1::PARAMETER, kind: "unit", section: "6.2", unit: &unit, start, meta: &meta, source: datafile::SOURCE_HP_STATUS, readings: &readings, value: pwr1::value_json(&d.sets, &d.copied), checks: &d.checks, encoded: Some(&encoded) };
    write_data_file(&f, out_dir)?;
    if f.verdict() {
        let hex: String = encoded.iter().map(|b| format!("{b:02x}")).collect();
        println!("to store it (a radio session step, with ON8ST's go): g7250ctl calibration add ADDR --secret-file F --entry {}={hex} --source \"{}\" --backup FILE", pwr1::PARAMETER, f.name());
        if let Some(n) = g7250ctl::calset::effect_note(pwr1::PARAMETER) {
            println!("{n}");
        }
        Ok(exit::OK)
    } else {
        Err((exit::STATUS, "P-PWR-1: a check failed; the file holds no encoded value".into()))
    }
}
