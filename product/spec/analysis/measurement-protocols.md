# Measurement protocols for the radio days

> **Update 2026-12-05:** ON8ST accepted every proposed decision 0084–0115 as the answer sheet
> recommends (spec/draft bc0335a; (a) throughout, except 0094 (b), 0113 (c), 0114 (b), 0115 (a)),
> and the 14 emulator tests are numbered (T-A3-E01..E09 → T-A3-69..77, T-B10-E01..E05 →
> T-B10-49..53). Where this file calls those decisions or tests "proposed", they are now accepted
> and in force; the proposed Annex P encodings are in Table P-1.

- Status: analysis, 2026-12-01; the reserved radio bench of the first radio phase added
  2026-12-26 (0.2a, ON8ST). Changes nothing normative. The steps, the equipment and the pass
  criteria are proposals for ON8ST. Changing one is a change to this file, and ctl is told of it
  (section 0.6). The protocols cover P-RX-2, P-SEN-1, P-SEN-2, P-SEN-3, P-PWR-2, and the TX
  calibration (P-PWR-1 and P-PWR-5).
- Inputs:
  - the spec at spec/draft 4c6e54a: Annex P (freeze rule, "P-RX-2 route", Table P-1), A1.12,
    B9.3, Table A3-2, A3.4a, A3.4c, T-B6-28;
  - the proposed decisions these protocols build on: 0094 (unit and board values), 0095
    (Tables P-2 and P-3), 0098 (`GET_SENSORS_RAW`), 0105 (measurement build), 0106 (Table P-4).
    Where one of these is answered other than (a), or (b) for 0094, the protocol that uses it
    changes; section 7 lists which.
  - `analysis/measured-values-p-rx-2-p-sen-p-pwr-2.md`, which says where each value lands.
- For: ON8ST at the bench; openg7250-ctl, which builds the tools that drive the steps and write
  the data files (section 0.6); fw and tb, for what a measurement build must do.

## 0. Common to every protocol

### 0.1 Order of the days

The order runs from no RF to RF, and from the lowest power up. It follows ctl's RUNBOOK (ctl/main
c7e48e4, "The radio day, end to end"; agreed by the openg7250 session on 2026-12-06): the
unkeyed RF-path checks run as step 3b, after P-RX-2, because check 1 reads the generator through
the receive path, which needs P-RX-2 (they were step 0 until 2026-12-06; 0123 asks only that
they come before any keyed step). `analysis/radio-day-checklist.md` gives each step's output and
what it unlocks.

| Step | Protocol | RF | Build |
|------|----------|----|-------|
| 1 | P-RX-2 capture (1.1) | none from the radio | factory firmware |
| 1a | Capture including transmit (1.4): hardware facts only, for the HIS | keyed by the factory firmware, its lowest power, into a dummy load | factory firmware |
| 2 | P-RX-2 confirmation, T-B6-28 (1.2) | none (receive only) | test build |
| 3 | P-SEN-1 supply constant (2.2) | none | measurement or release build |
| 3b | Unkeyed RF-path checks (0.7; 0123), then their values built in and the build flashed again | none: T/R and relays driven unkeyed, no drive | measurement build, flag cleared |
| 3c | The keying build: the measurement build with 3b's values and the HIS pin facts (E-PINS, P-TX-1) from the cleared HIS, flashed; then the gates of the first key | none | measurement build, flag cleared |
| 4 | P-PWR-5 bias (6.1) | keyed, zero DUC samples | measurement build, cap 5 W |
| 5 | P-SEN-3 leakage (4) | keyed, zero DUC samples | measurement build, cap 5 W |
| 6 | P-PWR-1 and P-SEN-1 power, up to 5 W (6.2, 2.3) | keyed | measurement build, cap 5 W |
| 7 | P-SEN-1 detector kind and reverse power (2.4, 2.5) | keyed | measurement build |
| 8 | P-PWR-1 and P-SEN-1 power to the band maximum (6.2, 2.3) | keyed | measurement build, cap raised step by step |
| 9 | P-SEN-2 (3) | keyed | measurement build |
| 10 | P-PWR-2 (5) | keyed | measurement build |

Each step uses only values that earlier steps have set; the cap of 0105 item 4 is raised only
after the step before it has passed. No keyed step (4 to 10) runs before 3b has passed and its
values run on the radio.

Builds and flashes before the first key (fw-m2's end-to-end check, 2026-12-06). The build
flashed again after 3b holds 3b's values but still keys nothing: fw's key sequence refuses to key
until it holds the HIS pin facts (E-PINS: SEND, the chain B TX bits, the transmit enable, PA10)
and P-TX-1. Those come from step 1a through the RE side and the gate, so they reach fw only once
the HIS is cleared, usually after the day of 1a. Step 3c is therefore its own build: 3b's values
and E-PINS and P-TX-1 together, flashed, before step 4. If the cleared HIS is in before 3b's
reflash, that one build serves both. After the 3c flash, before step 4: the preflight reads,
through `READ_LOG`, fw's start lines since that start, "measurement build: P-RF-2 <hex|none> P-RF-3
<hex|none>" and "measurement build: chain A bits ..." (fw 0bb3282), which show a measurement
build running with 3b's values (no version string marks a measurement build: `IDENTIFY` and
discovery carry numeric versions), and that the build holds the pin facts; then P-SYS-1
shown or mitigated (0093) and ON8ST's go for keying (E-GO), which on the reserved bench of
0.2a is the bench condition for as long as the set-up holds (ON8ST, 2026-12-26; fw's assert in
`BoardRf::key` goes in its own reviewed commit, `analysis/m4-test-needs.md` section 1). A 5-byte `RF_PATH_TEST` after 3c's
flash still needs the power removed before step 4 (0127). Each measurement build is flashed by
SWD into the running slot, never installed as an update (a trial is never confirmed; proposal in
`analysis/radio-day-checklist.md` section 4.5).

### 0.2 Bench rules (every keyed step)

These are the bench conditions of 0105 item 6, and the rule of 0109 that no check raises a limit:
- a dummy load rated for the cap in force on the antenna port in use, a dummy load on the other
  port, and no antenna connected. A HackRF SDR behind a 60 dB attenuator always counts as a dummy
  load with a receiver connected (ON8ST, 2026-12-06); the attenuator is then the load and is rated
  for the cap in force as a dummy load is (at 100 W, +50 dBm, the SDR sees −10 dBm);
- an external wattmeter in line, read for every keyed step; the operator at the bench for every
  keyed step;
- the provisional limits of the measurement build (0105 item 5) stay in force; no step raises
  one to make a reading;
- a supply within 13.8 V ± 15 % ([G7250-MAN]), never above it; the one exception is the
  under-voltage sweep of protocol 5, which goes below the range (to 11.0 V at the lowest), never
  above it (O5);
- each keyed step at most 30 s of continuous TX (0105 item 5), with the PA temperature read
  between steps.
- **the I&Q feed while a test holds PTT** (proposed, for ON8ST; the provisional "zero for every
  test" rule of 2026-12-01 is withdrawn, because zero broke T-A3-02, -14 and -24): on the radio
  the bench sends no I&Q that a test did not ask for, so a PTT key with no samples ends in the TX
  IQ underrun of B10.5 (unkey reason 3). In the keyed stage only (the measurement build, its 5 W
  cap, the dummy loads and the wattmeter confirmed), a test that holds PTT without I&Q of its own
  declares the feed it gets, and the result logs it:
  - **quiet** (a small constant non-zero sample, as the reference model's I = +64): RF is
    commanded, so the SWR and fault tests see a transmission to judge;
  - **zero** (every I and Q exactly 0): no RF is commanded, so the "RF while not keyed" check runs
    from `t_blank` on inside the transmission (A3.9a item 6), and only the carrier leakage of
    P-SEN-3 reaches the load; for the tests that judge "RF not commanded";
  - **its own**, as the CW carrier of 2.3 and 6.2.
  tb's declared feed is the proposal: quiet for the SWR and fault tests, zero where a test judges
  "RF not commanded".

### 0.2a The reserved radio bench of the first radio phase (ON8ST, 2026-12-26)

ON8ST's bench for the first radio phase (relayed by the openg7250 session, 2026-12-26):
- no antenna; RF port 1 through a Nissei DG-503 SWR and power meter, then a 60 dB attenuator
  (50 Ω, rated 100 W) into a HackRF on a host's USB (at 100 W about −10 dBm at the HackRF); RF
  port 2 into a 100 W dummy load; the radio on Ethernet. The DG-503 stays in line: 1.6 to 60 MHz
  (and 125 to 525 MHz), 0 to 200 W, accuracy ±5 % (the manual does not say of reading or of full
  scale), insertion loss under 0.1 dB, 50 Ω; calibration points 14 and 50 MHz on HF, HF
  forward power aligned at 28.5 MHz and 100 W against a Bird 4421, and a final check of every
  calibration point ([DG503-SM] 1.2, 2.4, 2.6); rated by ON8ST to stay in line continuously
  (ON8ST, 2026-12-26). Both ports are loaded for any cap up to 100 W: the attenuator counts as the dummy
  load with a receiver connected (0.2, ON8ST 2026-12-06).

**The bench condition.** While the radio is in this reserved set-up, the radio may transmit
whenever a step needs it, without a separate go, always at the least power the measurement
strictly needs: up to 100 W only for a measurement that depends on high power, every other one at
limited power (in this file: the 5 W cap of 0105 item 4 or the step's own lower figure). It
replaces "ON8ST's go" for keying (step 1a's go of 2026-12-06 and E-GO, 0.1) for as long as the
set-up holds. It does not replace a decision: 0093 (P-SYS-1 shown or mitigated before this
firmware's first key), 0105 items 4 to 6 (the caps, the provisional limits, the bench conditions)
and 0.2's rules stay in force, with one change ON8ST made for this bench: **the HackRF reading
through the 60 dB attenuator replaces the external wattmeter** of 0.2 and 0105 item 6, also for
absolute power values, corrected against the in-line DG-503 as below, not by a separate
calibration (ON8ST, 2026-12-26; dated notes in 0105). Where a step below names the wattmeter or the external meter (2.3, 2.4, 2.5,
3, 5, 6.2, and the drive cap raised after reading the meter, 0105 item 4), on this bench it is that
reading (the HackRF reading plus 60 dB, in mW, with the correction of the DG-503 comparison
below); the data file names the HackRF, the attenuator and the DG-503 in `equipment` as the meter.
On this bench the DG-503 is the reference (ON8ST, 2026-12-26), and its uncertainty replaces 0.3's
"uncertainty ≤ 5 % of reading" for the meter. The manual gives ±5 % flat ([DG503-SM] 1.2); this
spec reads it conservatively, from the calibration points and the 28.5 MHz, 100 W alignment
([DG503-SM] 2.4, 2.6), as ±5 % between 14 and 50 MHz near high power, larger and not stated below
14 MHz and at low power (gate review 346 N1, N2). It replaces the
HackRF's known error margin of gate review 340 N1 (ON8ST, 2026-12-26), which the 100 W stop rule
and the P-PWR-1 and P-SEN-1 values carried until then. The checks that compare a radio word with
the meter (2.3-a, 2.5-a, 5-swr, 5-sen1) keep their tolerances against the corrected HackRF
reading.

**The DG-503 comparison** (ON8ST, 2026-12-26), once on this bench, before any step above 5 W:
- per band, for example 3.5, 7, 14, 28 and 50 MHz (50 MHz only once its `tx_band` maximum is above
  0 W, P-PWR-2), at a few levels, for example 5, 25 and 100 W: key a CW carrier at the band's
  centre and record, during the settled key, the meter's forward reading (read by ON8ST) beside
  the HackRF reading plus 60 dB, and the offset in dB (meter over HackRF) per band and level. 100 W
  is read only because this is a high-power check; every other row at the least power it needs.
  The 5 W rows are read before the first step above 5 W; a row above the cap in force waits until
  0105 items 4 and 5 allow the cap to reach it, as in step 8, and no step reading at that level
  counts before that row is recorded. The bench condition and the power rules stay as above;
  never above 100 W;
- logged as rows `"check": "0.2a-meter"` (`"band"`, `"level_w"`, `"meter_w"`, `"hackrf_w"`,
  `"offset_db"`) in the data file of 6.2, the meter named in `equipment` with its model, serial
  and calibration state (0.5);
- the DG-503 is the reference (ON8ST, 2026-12-26): the HackRF readings get the recorded
  correction (the offset of the same band, or else the nearest band recorded, at the nearest
  level recorded), and `equipment` names the DG-503 and the correction applied. A reading taken
  before the comparison (steps 6 and 7 at 5 W or less) gets the correction once it is recorded;
  `readings` keep the uncorrected HackRF value beside the corrected one;
- a large disagreement, more than 3 dB (a factor 2 in power), or an offset on one band that
  changes by more than 3 dB between levels, stops the step and goes to ON8ST as a question
  (ON8ST, 2026-12-26).

**The spectrum analyser on this bench** (ON8ST, 2026-12-26):
- protocol 4 step 1's leakage at 0.3's −90 dBm is read once, unkeyed, with the HackRF directly at
  each port without the attenuator, run by the host, ON8ST rewiring on the host's call, under hard
  preconditions (the TX lock closed, the CTRL cable off and nothing on the rear contacts, the
  HackRF's bias tee off, among them) and with no keying, session, flag, arm or `RF_PATH_TEST` while
  the HackRF is on a port that way (`analysis/operator-instruction-p-sen-3-leakage.md`; ON8ST,
  2026-12-26, in place of the mini analyser named earlier that day). That unkeyed reading counts as
  step 1's leakage (ON8ST's choice (A)); a band whose HackRF floor is not 10 dB below −90 dBm gives
  an upper bound, named so. The HackRF's floor plus 60 dB is never a leakage reading;
- the −43 dBc second-harmonic check of protocol 5's 50 MHz step runs on the HackRF through the 60
  dB attenuator, after this sanity check on the bench, before any harmonic reading counts: at
  limited power (within the 5 W cap) on one confirmed band, read the fundamental and the second
  harmonic at two HackRF gain settings 10 dB apart. A harmonic produced by the radio keeps its dBc
  within 1 dB; one produced in the HackRF changes with its gain. The check passes when the dBc
  agrees within 1 dB, the harmonic is at least 10 dB above the HackRF's floor at the setting used,
  and the fundamental stays within the HackRF's rated input. Logged as a row `"check":
  "0.2a-harmonic"` with both settings in the protocol 5 file; if it fails, the harmonic rows do not
  count and the 50 MHz step stops before the cap is raised.

**Stop rules added** (each stops the step; the step's data file is kept with `verdict` "fail" or
left open, 0.4):
- the set-up changes (an antenna, another load, the attenuator out): the old rule returns, TX
  only after measured values and an explicit go from ON8ST; a step that needs another load (the
  mismatched loads of 2.5 and 5) is such a change;
- never above 100 W: the flag's cap is never set above 100 W, whatever a band's maximum;
- stock firmware stays reinstallable: no write to the vendor bootloader or the option bytes, and
  the EEPROM read only. The measurement build's SWD route writes a slot range only
  (`analysis/radio-day-checklist.md` section 4.5); F1 reads the option bytes only (B4).

**Per step on this bench** (the steps of 0.1):

| Step | Runs on this bench | Power it needs | Needs beyond the bench |
|------|--------------------|----------------|------------------------|
| 1, 2, 3 | yes (no RF from the radio; 1 and 2 with the generator through its attenuator, the signal-generator rule) | none | the logic analyser (1), the generator (1, 2), the laboratory supply and DMM (3) |
| 1a | yes, under the bench condition | the factory firmware's lowest power | the logic analyser |
| 3b, 3c | yes | none (unkeyed, no drive, bias 0) | the generator and scope (0.7) |
| 4 (6.1 bias) | yes | zero DUC samples: no RF commanded, leakage only; cap 5 W | the supply readout (current) |
| 5 (4 steps 1–4) | step 1's leakage: once, unkeyed, the HackRF directly at each port, ON8ST rewiring (the operator instruction); steps 3 and 4 yes | none while the HackRF is at a port without the attenuator (1); CW at the 5 W cap (3) | the HackRF without attenuator (1); scope (3) |
| 5 (4 step 5, RF-gone decay) | yes, but after step 8: the band maximum needs step 8's cap (0.1's order; gate review 340 N3) | high: the band maximum, at most 100 W (the decay is measured from it) | scope |
| 6 (6.2, 2.3 to 5 W) | yes | limited: up to the 5 W cap | the HackRF reading as the meter (above) |
| 7 (2.4; 2.5-b into 50 Ω) | yes | limited: 50 % (2.4) and 25 % (2.5) of the cap in force | the HackRF reading as the meter; two-tone I&Q (2.4) |
| 7 (2.5 into 25 Ω and 100 Ω, 2.5-c) | no: another load is a set-up change | — | the mismatched loads, then the old rule |
| before 8 (the DG-503 comparison, above) | yes | 5 W rows within the cap; 25 W and 100 W rows only as the cap allows, 100 W only because it is a high-power check | the DG-503, read by ON8ST |
| 8 (6.2, 2.3 to the band maximum) | yes | high: up to each band's maximum, at most 100 W, the cap raised step by step | the HackRF reading at each cap |
| 9 (3.1 unkeyed; 3.2 power response) | yes | none (3.1); limited, 50 % of the cap (3.2) | scope |
| 9 (3.3 temperature response) | yes | the cap in force, no higher than a measurable rise of the PA temperature needs, at most 100 W | thermocouple |
| 10 (5: T1–T4 offset, under-voltage sweep, 50 MHz maximum) | yes | high: steady state at the cap, full drive, and the 50 MHz rating, at most 100 W | the HackRF reading as the meter, thermocouple, the HackRF as the analyser for the harmonic and IMD, after the sanity check above |
| 10 (5: `P_ssb_mean`) | yes | limited: a PEP within the cap, scaled to 100 W by the protocol | a mean reading: the HackRF reading as the meter (above) |
| 10 (5: S1, S2, `P_min`) | no: the SWR 2.0 and 3.0 loads are a set-up change | — | the mismatched loads, then the old rule |

The meter and the analyser are settled for this bench (ON8ST, 2026-12-26), as above; the DG-503 is
the reference, the HackRF readings corrected against it.

### 0.3 Equipment

| Role | Requirement |
|------|-------------|
| Dummy loads | 50 Ω, two, rated for at least the band maximum (Table A3-0) continuous for 30 s; return loss ≥ 26 dB (SWR ≤ 1.1) to 54 MHz |
| Mismatched loads | 25 Ω and 100 Ω (SWR 2.0), and 16.7 Ω and 150 Ω (SWR 3.0), each rated for 10 W at least |
| Wattmeter | reads forward and reflected power, average and PEP, 1.8–54 MHz, uncertainty ≤ 5 % of reading, with a calibration date. On the reserved bench (0.2a): the HackRF reading through 60 dB in its place, absolute power included, no separate calibration, corrected against a Nissei DG-503 SWR and power meter in line between RF port 1 and the attenuator (1.6 to 60 MHz, 0 to 200 W, ±5 %, insertion loss under 0.1 dB, 50 Ω, [DG503-SM] 1.2; rated by ON8ST to stay in line continuously), the reference of this bench by 0.2a's comparison: the uncertainty the manual's ±5 % flat, read by this spec conservatively from the calibration points and the 28.5 MHz, 100 W alignment as ±5 % between 14 and 50 MHz near high power, larger and not stated below 14 MHz and at low power (ON8ST, 2026-12-26; gate review 346 N1, N2) |
| Attenuator and spectrum analyser | 40 dB or more, rated for the band maximum; the analyser reads to −90 dBm (leakage, protocol 4; purity, protocol 5). On the reserved bench (0.2a): the HackRF through 60 dB for purity after its sanity check; the leakage once with the HackRF directly at the port, unkeyed |
| Laboratory supply | adjustable 11.0–15.9 V, at least 25 A, current readout; DMM on the radio's supply terminals, uncertainty ≤ 0.2 % |
| Thermometer | a thermocouple on the PA heat spreader next to the temperature sensor, uncertainty ≤ 1 °C |
| Oscilloscope | two channels, ≥ 100 MHz, with a detector or RF sampler at the dummy load (protocols 3 and 4) |
| Receiver as a load | a HackRF SDR behind a 60 dB attenuator, the attenuator 50 Ω and rated as a dummy load is; counts as a dummy load with a receiver connected (ON8ST, 2026-12-06; 0.2). On the reserved bench (0.2a): the attenuator 60 dB, 50 Ω, rated 100 W (ON8ST); the HackRF One's maximum input −5 dBm, more risking permanent damage, up to +10 dBm only "in theory" with its front-end RX amplifier off, the documentation warning that a software or user error could enable the amplifier and cause permanent damage, so −5 dBm is the working limit ([HACKRF-DOC], "Maximum input power"), so 100 W through 60 dB, about −10 dBm, stays 5 dB inside it; above 5 W the HackRF's front-end amplifier off and its gains low (gate review 340 N2) |
| Signal generator | 1.8–54 MHz, −120 to −20 dBm, under the signal-generator rule ([HIS] HIS 90) (protocol 1) |
| Logic analyser | ≥ 11 channels, passive probes, for PE0–PE10 (protocol 1.1; Annex P "P-RX-2 route") |
| Host | g7250ctl with the tools of section 0.6; a [P2] host for the DUC samples and the drive level |

Every instrument used is named with its model, serial and calibration date in the data file
(0.5).

### 0.4 Pass criteria in general

A protocol passes when every check in its section passes. A failed check stops the protocol:
the value is not written, the data file is kept with `verdict` "fail", and the failure goes to
ON8ST. A unit value enters the calibration set only from a data file with `verdict` "pass"
(A1.12; for P-RX-2, Annex P "P-RX-2 route"). A board value enters Table P-1 only through a
spec change (0094 (b)).

### 0.5 The data file

One file per protocol run and unit: JSON, UTF-8, named `<mac>-<parameter>-<YYYYMMDD>T<HHMMSS>Z.json`
(the MAC as 12 lower-case hex digits, the parameter as in Table P-1, the UTC start time of the
run, for example `0011223344aa-P-SEN-1-20261215T100000Z.json`); a file is never overwritten.
Common fields:

```
{
  "format": "g7250-measurement/1",
  "parameter": "P-SEN-1",                 // the Table P-1 id
  "kind": "unit",                         // "unit" or "board", as 0094 proposes
  "protocol": "measurement-protocols.md 2, spec/draft <commit>",
  "unit": { "mac": "0011223344aa", "serial": "<label on the radio>" },
  "build": { "fw_version": 0,             // discovery byte 22, a number (B3)
             "beta": 1,                   // discovery byte 23, non-zero in a measurement build
             "version_string": "1.2.300", // IDENTIFY tag 4, MAJOR.MINOR.BUILD, no suffix
             "start_lines": [ "measurement build: P-RF-2 <hex|none> P-RF-3 <hex|none>",
                              "measurement build: chain A bits ..." ] },  // READ_LOG since the last start (fw 0bb3282)
  "date": "2026-12-15T10:00:00Z",         // UTC, start of the protocol
  "operator": "ON8ST",
  "equipment": [ { "role": "wattmeter", "model": "...", "serial": "...", "cal_date": "2026-06-01" } ],
  "conditions": { "supply_mV": 13800, "ambient_mC": 21000 },
  "source": "get_sensors_raw",            // where raw words came from: "get_sensors_raw" (0098) or "hp_status" (B9.3)
  "readings": [ ... ],                    // the protocol's rows, section by section below
  "value": { ... },                       // the fields of the parameter's encoding, by name
  "checks": [ { "id": "2.3-fit", "pass": true, "detail": "..." } ],
  "verdict": "pass",                      // "pass" only if every check passes
  "encoded": "<hex>"                      // optional: the value bytes ctl derived from "value"
}
```

Rules:
- In `value`, every field of the parameter's encoding (Table P-1 for P-RX-2, Table P-2, P-3 or
  P-4) appears under the snake-case form of its name, as an integer in the table's own unit
  (10⁻⁶, mW, m°C, mV, µs, ms, ns). So the bytes follow from `value` alone, MSB first (B2.5),
  and ctl can check the result against the table's rules: a length or rule that fails gets 48
  on the radio (A1.12 item 1). The table's rules are checked on a file whose verdict is "pass"
  only: only such a file gives `encoded`, enters a set or a spec change. A file whose verdict is
  "fail" or "open" is checked for its form (the common fields, `checks`, `verdict`), and its
  `value` may be partial or hold placeholders; it carries no `encoded`.
- `readings` holds every logged row, used or not: one object per row, keyed by the logging
  tool's CSV column names, in the CSV's units (counts, dBm, Hz, mW); text columns (section,
  label, settings, frame bytes, note) are JSON strings, never numbers; with `"used": true` on the
  rows the derivation uses. A used row may hold columns the derivation ignores (for example the
  exciter words of a 2.3 row, 2.3). A row may carry its own `source`, overriding the envelope's. So a
  value can be derived again from the file alone.
- **The settled key.** Words read while keyed count only from 50 ms after the PTT edge to the end of
  the key (a bench choice, O5): earlier words come from before the radio keys or from the detector's
  rise, and averaging them put a rehearsal's 2.3 fit about 13 % off (ctl). Protocol 3 runs after
  the power steps; if it gives a detector response time above 50 ms, the derivations of 2.3, 2.5
  and 6.2 are run again with a settle time of at least that response, from the kept words, or with
  the steps measured again. The kept words: g7250ctl writes `<sweep>.words.csv` beside each keyed
  sweep, with one row per status packet of each keyed step (`step`, `t_ms` from the PTT edge,
  negative before it, then the raw forward, reverse, exciter, supply and `adc0_max` words). A run
  again with a longer settle marks each reading it derives with `"settle_ms"`; a step with no
  packet that late needs a longer key. For 6.2 the value is the wattmeter's, so only the
  readings' raw columns change there.
- Until 0098 is in force, raw words come from the High Priority status (`source` "hp_status":
  owner only, forward, reverse and exciter power and supply only, at the status rate of B9). The
  temperature and current steps of protocols 3 and 5 then cannot run (O3).
- For a unit value, ctl writes `encoded` as one entry of `SET_CALIBRATION` (Table M-5). For a
  board value, ctl prints the row of Table P-1 for the spec change, and nothing is written to
  the radio (0094 (b)).

### 0.7 Unkeyed RF-path checks (0123)

Step 3b of 0.1, after P-RX-2 and before any keyed step, with no drive and the PA bias at 0, dummy loads on both ports:
1. **Chain A TX filter bit per band.** For each `tx_band` entry, write the chain A frame with one
   bit 0–6 set and bit 7 clear; note the relay that clicks, then sweep a signal generator at a low
   level through the selected filter, unkeyed, to the receive path or a power meter: the passband's
   upper edge names the band the bit serves (HIS 85: one low-pass filter per bit, seven bands, HF to
   6 m; which bit is which is what this step confirms). Record the bit each band uses. A band whose bit is not confirmed stays not keyable in the measurement
   build.
2. **Relay settle time.** A scope on the relay lines (and on a relay contact where reachable) over a
   change between each pair of adjacent bands and between RX and TX states (T/R lines and chain A
   bit 7): the longest time from the command to a stable contact. Two adjacent bands that use the
   same confirmed bit have no change between them and are skipped. Provisional `t_settle` = that
   time + 10 % (O5).
3. **Guard time.** Provisional `t_rf_off` = 97.75 ms − the provisional `t_settle` (P-RF-3 mode 1; 0153);
   if not above 0, stop and report.
4. The three values are built into the measurement build (never a release); fw's build then keys
   under the flag. Data file: one record with the bit per band, the measured settle times and the
   two provisional values (below).
5. **ATU and antenna latches** (0127; checked after 1–3, since the power must be removed before any
   keyed step after it). With `RF_PATH_TEST` of 5 bytes (chain A frame 0, T/R state 0; a 5-byte
   command never ends the test state, Annex P): first a reference command with all three latches
   at 0, recording which relays change at it (the power-on state, [HIS] HIS 90); then for each of
   PD13, PG2 and PG5 and each bit 0–7, that bit set alone and then all three latches back to 0, so
   that each command changes one bit only and never more than one bit of a latch is set; record the
   relay that clicks at the set (`relay_clicked` "" when none). This is the relay map of [HIS] HIS
   90 (ATU latches row) and its bench exception: PD13 bits 0 and 1 are never set together, and bits
   2 and 3 are unequal only in the steps of bit 2 and bit 3 themselves (HIS 85, PD13 constraint,
   HYPOTHESIS); for PD13 bits 4–5, also which antenna port connects (an ohmmeter between the port
   and the radio's input, or a low-level generator through the receive path, as check 1). These are
   hardware facts: they go to the RE side, which puts them into the HIS through the gate, and
   P-ATU-1 and P-ANT-1 are fixed from the cleared HIS by a spec change (0122). Then the radio is
   powered off (DC removed) before any keyed step.
6. **SEND** (0127): in the 2-byte form, so no latch is written, check 2's receive and transmit
   states on the first confirmed band (its bit with T/R state 0, then `bit | 0x80` with T/R state
   1), a passive probe of at least 1 MΩ on the rear SEND contact against the chassis; only if it
   shows no change, a pull-up of at least 10 kΩ to at most 5 V from a bench supply. Which T/R line
   moves SEND is a hardware fact for the HIS, as step 1a's (1.4). T/R state 1 sets the four T/R
   lines together, so this step gives SEND's levels in receive and transmit but not its line;
   the line comes from step 1a's capture, or from a test state per line, which needs a decision
   (`analysis/radio-day-checklist.md` section 4.3 point 5; 2026-12-25). Then, for what chain A
   bit 7 drives: frame `0x80` with T/R state 0 (bit 7 alone, the T/R lines at their receive
   levels, the PA DAC in reset), with check 1's receive-path signal; a drop of that signal or a
   click on the antenna path is recorded as a T/R relay; no change, as not shown to be a T/R
   relay (the PA enable not shown either); a fact for the HIS either way. It goes in the operator's notes with the capture files, not in the data file below, whose
   format stays as ctl writes it.

The writes are made with `RF_PATH_TEST` (0125, measurement build, flag cleared, no session): one
command per bit for step 1 (frame with that bit, T/R state 0), and pairs of commands for each
band change and for receive to transmit and back for step 2 (the reply's uptime triggers the
scope). The receive state is the band's filter bit with T/R state 0; the transmit state is the
same bit with bit 7 set (`bit | 0x80`) and T/R state 1, so the T/R relay or PA-enable line of bit 7
(HIS 85) moves with the T/R lines, while PB14 holds drive and bias at 0. Each test state lasts at most 2 s unless renewed; the tool ends with frame 0, T/R state 0.

**The 0.7 data file** (fields fixed 2026-12-06 with ctl). As 0.5, with:
- name `<mac>-P-RF-path-<YYYYMMDD>T<HHMMSS>Z.json`; `"parameter": "P-RF-path"` (P-RF-1 to P-RF-3
  provisional, 0123); `"kind": "board"`; `"protocol": "measurement-protocols.md 0.7, spec/draft
  <commit>"`; `"build"` the measurement build; `"equipment"` with the scope and the generator, and
  `"check1_method": "receive_path"` or `"power_meter"`.
- `readings`, check 1, one row per `tx_band` entry and bit tried: `"check": "0.7-1"`,
  `"band_index"`, `"band_start_hz"`, `"band_stop_hz"` (from the record), `"bit"` (0–6),
  `"relay_clicked"` (text), `"edge_hz"` (the passband's upper edge: the frequency 3 dB below the
  passband level), `"used"`.
- **Confirmed, a rule**: a bit is confirmed for a band when a relay clicked for it and its
  `edge_hz` is at or above the band's `band_stop_hz` and below 2 × `band_start_hz` (so the second
  harmonic of the band's lowest frequency is attenuated). Where several bits qualify, the one with
  the lowest edge. A band with no qualifying bit has `bit` null in `value` and is not keyable.
- No `source` field: 0.7 reads no raw words (0.5's `source` is for raw words only).
- `readings`, check 2, one row per change measured: `"check": "0.7-2"`, `"from"`, `"to"` (`"band
  <n>"`, `"rx"`, `"tx"`), `"settle_us"` (an integer, µs, from the command to a stable contact; the
  scope's own resolution, at least 10 µs), `"used": true`.
- `readings`, step 5 (0127), first the reference command's row, with `"latch": "all"`, `"bit"`
  null and `"relay_clicked"` the relays that changed at it ("" when none; the power-on state);
  then one row per latch bit: `"check": "0.7-4"`, `"latch"` (`"PD13"`,
  `"PG2"`, `"PG5"`), `"bit"` (0–7), `"relay_clicked"` (text), and for PD13 bits 4–5
  `"antenna_port"` (`"ANT1"`, `"ANT2"`, `"none"`); step 6 one row: `"check": "0.7-5"`,
  `"send_line"` (the T/R line that moves SEND, as `"PF4"`, `"PF6"`, `"PC7"`, `"PH11"`, or null; null when the step cannot tell, which with all four lines moving together is the rule),
  `"send_mv_rx"` and `"send_mv_tx"` (integers, mV, the probe's reading in each state), `"pull_up"`
  (true or false; the resistor and voltage in `"note"`). Hardware facts
  for the HIS: they enter neither `value` nor `encoded`, and no check judges them.
- `value`: `"chain_a_bit"` (one entry per `tx_band` entry, 0–6 or null); `"t_settle_us"` = the
  longest `settle_us` × 1.1, rounded up to the µs; `"recommand_before_settled"` 0; `"mode"` 1;
  `"p_rf_off_mw"` 0; `"t_rf_off_us"` = 98 750 − `t_settle_us`, rounded down to the µs.
- `encoded`: an object, `{"P-RF-2": "<hex>", "P-RF-3": "<hex>"}`, each in its Table P-4 encoding,
  so fw builds them in unchanged; P-RF-1 has no encoding and is built in from `chain_a_bit`.
- `checks`: `0.7-1` per band (pass when confirmed; a band not confirmed is listed in `detail` as
  not keyable, and is not a fail); `0.7-2` pass when every change step 2 makes was timed: between
  each pair of adjacent confirmed bands with different bits and receive to transmit and back (otherwise the longest
  could be understated, ctl); `0.7-3` pass when `t_rf_off_us` > 0. `verdict` "pass" when `0.7-2`
  and `0.7-3` pass and at least one band is confirmed; "fail" otherwise.

### 0.6 ctl

openg7250-ctl builds the tools against these protocols: the loggers (raw words through
`GET_SENSORS_RAW`, 0098; the readings an operator types in from the instruments), the
derivations of each section, the checks, and the data file of 0.5. Each data-file form is sent
to openg7250-ctl when it is fixed here (copy to openg7250). A later change to a form goes out
the same way, with this file's commit.

## 1. P-RX-2: the FPGA configuration frame

Annex P "P-RX-2 route" (0060): from the unit's factory calibration, confirmed by T-B6-28 on that
unit. No RF from the radio.

### 1.1 Capture

1. Factory firmware, receive only, under the signal-generator rule ([HIS] HIS 90): the generator
   on the antenna port in use, only through an attenuator rated for the radio's full transmit
   power (or a reverse-power-protected generator), a dummy load on the other port, and no PTT,
   key or CAT transmit command.
2. Logic analyser on PE0–PE10 with passive probes (Annex P "P-RX-2 route").
3. For every rate this firmware offers (48, 96, 192, 384 ksps; 384 only once P-NET-1 allows it,
   B6) and for at least two receive frequencies (the lowest and the highest band in use, for
   example 1.85 and 50.1 MHz): set the rate and the frequency on the factory firmware and
   capture every 0x01 frame it writes.
4. Change one other setting at a time (mode, filter, attenuator, preamplifier) at one rate and
   frequency, and capture again. A byte that changes with one of these is marked dependent.

Readings: one row per captured frame: rate set (ksps), frequency set (Hz), the other settings,
all frame bytes (hex), capture time.

Checks: 1.1-a every offered rate has at least one frame at two frequencies; 1.1-b bytes 0 and
9–18 are the same at every frequency for one rate (a byte that changes with frequency fails
1.1-b and goes to ON8ST); 1.1-c no byte used is marked dependent (Annex P "P-RX-2 route": a
dependent byte is not reused until its dependence is known); a rate that fails is not
offered.

### 1.2 Confirmation (T-B6-28)

Test build, RF section in the A3.6 safe state, the generator and the dummy load as in 1.1 (the
signal-generator rule), and a power meter or the forward-power word logged while the frame is
written (1.2-a). The frame written from the values of 1.1. Steps and pass criteria are
those of T-B6-28:
- 1.2-a writing the frame keys nothing: the forward-power word stays at its idle value (at most 4
  counts above its idle maximum, as the 2.2-b spread; a bench choice, O5), a wattmeter reading
  where one is in line stays below `P_rf_off`, and SEND stays released (a bench check);
- 1.2-b a tone at f₀ + Δ with DDC0 at f₀ appears at +Δ within 10 Hz + 1 ppm;
- 1.2-c with the flags applied, f₀ + Δ appears above the centre and f₀ − Δ below it, each image
  at least 30 dB down;
- 1.2-d the same tone gives the same level within 1 dB at every rate;
- 1.2-e the results repeat after a power cycle.

Readings: per rate: f₀, Δ, the frequency and level of the tone and of its image as received.

### 1.3 Data file `value` (Table P-1, P-RX-2 row)

```
"value": {
  "flags": 0,                    // u8: bit 0 I and Q swapped, bit 1 spectrum inverted
  "tuning_word_offset": 1,       // u8: 1 or 5
  "other_tuning_word": 0,        // u32, from the capture at its lowest frequency
  "word_at_offset_19": 0,        // u32, as captured
  "rates": [ { "rate_index": 3, "byte_0": 0, "bytes_9_18": "<20 hex digits>" } ]
}
```

`rate_index` keeps its name in the file format and holds byte 23 of the captured frame, as
captured; byte 23 is not the rate index ([HIS] HIS 80 at his/next 4333c01a; correction to 0060,
2026-12-20). The rate index is byte 18 bits 7:6, the last of `bytes_9_18` (PROBABLE); `bytes_9_18`
is 10 bytes in frame order. Only rates that passed 1.1 and 1.2 appear. Kind: unit.
Checks: 1.3-a the value agrees with the capture (byte 0, bytes 9–18, frame byte 23 as captured, the
rate index in byte 18 bits 7:6 matching the rate captured, and the two u32 words from the capture at its lowest frequency); 1.3-b the value holds
exactly the rates that both runs of 1.2 measured. For 1.1-c the bytes compared are 0, 9–18,
19–22 and 23, between a frame with one other setting changed and the default frame at the same
rate and frequency.

### 1.4 Capture including transmit (step 1a)

ON8ST's go (2026-12-06), on the reserved bench of 0.2a the bench condition (2026-12-26): on the
radio day, before 3b, the factory firmware is keyed through the controller, at its lowest power,
into a dummy load (or the HackRF behind 60 dB, 0.2), with the bench rules of 0.2 (wattmeter,
operator, at most 30 s per key). The logic analyser's probes stay
passive. It is the capture [HIS] HIS 90 names for HIS-02 (the radio including transmit), widened
to the lines the HIS 85 radio checks name:
- the FPGA bus PE0–PE10 over a key and an unkey: the 0x01 frame with its transmit status bits
  (byte 0) and the word at offset 19 (HIS 80 "Open");
- SPI1 (PG11, PD7, latches PA11 and PH12) and the output enables PA10 and PH10: the chain A and
  chain B frames in transmit and receive, and when PA10 changes;
- the T/R lines PF4, PF6, PC7, PH11 and the rear SEND contact (high impedance), to tell which
  line is SEND (HIS 85 "Open").

**The step records hardware facts only**, with no reading of them here. The capture files go to
the RE side, which puts the facts into the HIS through the gate. The product side uses them
only from the cleared HIS (AGENTS.md rule 2), as P-TX-1, the transmit enable, which line is SEND,
the chain B TX bits and PA10's effect: the HIS pin facts fw's key sequence waits for (E-PINS,
`analysis/m4-test-needs.md` section 1). No data file of 0.5 and no set entry come from it.

## 2. P-SEN-1: detector laws and calibration

The constants of the [P2] Appendix A formulas of B9.3, in the encoding of Table P-2 (0095):
supply `V = x / N × c`; power `W = (x / N × c1)² / c2`. Raw words are read with
`GET_SENSORS_RAW` (0098) while keyed, at every reading.

### 2.1 Fixed before the steps

- *N*, the ADC full-scale divisor: from the HIS (HIS-11), not fitted. Without it the protocol
  does not start.
- `coupler`: 1 or 2, from the HIS (HIS-08) or, once P-ATU-1 is set, from the check in 2.5.
- *c2* = 50.0 (50 000 000 in 10⁻⁶) for every power quantity that is filled, so that `x / N × c1`
  reads as the RF voltage across 50 Ω. A quantity not filled has *c1* = *c2* = 0 (Table P-2). Only the ratio *c1* / √*c2* is fixed by the readings, so *c2* is a
  convention of this protocol.

### 2.2 Supply constant *c*

No RF. Set the supply to 11.8, 12.5, 13.2, 13.8, 14.5, 15.2 and 15.8 V. At each, read the DMM
and 20 `GET_SENSORS_RAW` supply words (kind 3), and use the mean.

Derivation: least squares through the origin of V against x / N gives *c*.
Checks: 2.2-a every point within 1 % or 50 mV of the DMM, whichever is larger; 2.2-b the
spread of the 20 words at one point is ≤ 4 counts; 2.2-c all seven points are measured.
Readings: `supply_set_mV`, `dmm_mV`, `raw_mean`, `raw_min`, `raw_max`.

### 2.3 Forward and exciter power

Measurement build, flag set with the cap in force (0105), a CW carrier (constant envelope, so
average = PEP on the wattmeter). For each `tx_band` entry, at its centre frequency, at drive
levels that give about 10, 25, 50, 75 and 100 % of the cap in force (up to the band maximum in
step 8): key for at most 10 s, read the wattmeter forward power and 20 forward and exciter raw
(words of the settled key, 0.5)
words, then unkey.

Derivation per band: least squares through the origin of √W against x / N gives
*c1* / √*c2*, hence *c1* with *c2* of 2.1, for forward power only. The exciter word measures
before the PA, and the wattmeter reads after it, so the wattmeter is no reference for it: the
exciter words stay in their rows as logged, unused by the derivation; no exciter constants are fitted, "filled" bit 2 stays
clear and the exciter constants are 0, until the HIS names a point where exciter power can be
measured (O7).
Checks:
- 2.3-a every point from 10 % to 100 % within 5 % of the wattmeter reading;
- 2.3-b the *c1* of every filled quantity (forward, and reverse from 2.5) within 2 % of its mean
  over all bands gives *n* = 1 (one set, the mean);
  otherwise *n* = `tx_band_count`, one set per band;
- 2.3-d every `tx_band` entry with a maximum above 0 W is measured, with five drive points each,
  and a 0 W entry (50 MHz until P-PWR-2) is named, not keyed and not missing, as in 6.2-d. With
  *n* = `tx_band_count`, the 0 W entry's set is that of the highest band measured, marked
  `"copied_from"` with that band's index (a protocol choice, O5, confirmed by ON8ST on
  2026-12-06); protocol 5's 50 MHz step checks
  it (5-sen1);
- 2.3-c if 2.3-a fails on a band, the formula does not fit there. The protocol stops, and the
  readings go to ON8ST (0097: a table of points for the safety core is then decided with the
  data).

Readings: `band_index`, `freq_Hz`, `drive`, `meter_fwd_mW`, `raw_fwd_mean`, `raw_exc_mean`,
`raw_fwd_min`, `raw_fwd_max`.

### 2.4 Detector kind

On one band at 50 % of the cap: key a CW carrier at PEP *P*, then a two-tone signal (two equal
tones 1 kHz apart) at the same PEP *P* on the wattmeter. A peak detector reads the same word for
both; a mean detector reads the two-tone at half the power (mean = PEP / 2).
The two-tone signal needs a host that sends two tones as DUC I&Q. g7250ctl's key path sends a
constant carrier only, so until it can, the 2.4-two_tone rows come from another P2 host that
sends two-tone I&Q under the same cap, or 2.4 waits and the detector kind is taken from the HIS
(HIS-11: PEP or average detector), with 2.4-a open.
Check: 2.4-a the two-tone reading over the CW reading, in power, that is (raw two-tone / raw CW)²
as power goes with the word squared (B9.3), is above 0.9 (peak), or between 0.4 and 0.6 (mean); anything else stops and goes to ON8ST. Kind 2 (PEP with envelope samples) holds only if
the HIS shows envelope samples reach the firmware (HIS-11); else 1 for a peak detector, 0 for a
mean detector.

### 2.5 Reverse power

On each band at 25 % of the cap, keyed into the 25 Ω and the 100 Ω load in turn (SWR 2.0, so
reflected = forward / 9): read the wattmeter forward and reflected power and 20 reverse words
(of the settled key, 0.5).
Derivation and checks as 2.3 on the wattmeter's reflected reading (2.5-a within 10 %, as the
reflected power is a ninth of the forward power). Also 2.5-b: into the 50 Ω load, the reverse
reading is below 1 % of the forward reading.
Check 2.5-c, the coupler (once P-ATU-1 is set): into the 100 Ω load with the ATU tuned, coupler 1 (between
PA and ATU) reads SWR near 1.0, and coupler 2 (antenna side) reads near 2.0.

### 2.6 Data file `value` (Table P-2)

```
"value": {
  "detector_kind": 1,            // u8: 0, 1 or 2 (2.4)
  "coupler": 1,                  // u8: 1 or 2 (2.1, 2.5)
  "filled": 11,                  // u8: bit 0 forward, 1 reverse, 2 exciter (clear, 2.3), 3 supply
  "n_divisor": 4095,             // u16, N (2.1); from the HIS
  "supply_c": 0,                 // u32, 10^-6 (2.2); 0 if bit 3 of filled is clear
  "sets": [ { "fwd_c1": 0, "fwd_c2": 50000000, "rev_c1": 0, "rev_c2": 50000000,
              "exc_c1": 0, "exc_c2": 0 } ]   // 1 or tx_band_count sets (2.3-b)
}
```

Kind: unit. Length 10 + 24 × *n* bytes (Table P-2).
Checks: 2.1-N and 2.1-coupler, the fixed values of 2.1 are given; 2.6-a the value meets the rules
of Table P-2 (length, values, the "filled" bits against the constants).

## 3. P-SEN-2: read rates, response and detection times

Encoding of Table P-4 (0106), one entry per sensor: kind and index as 0098, read period (µs),
response time (µs), detection time (ms), plausible range of raw words low and high (u16, low
below high; 0137). Kind: board (0094 (b)).

Steps, per sensor that `GET_SENSORS_RAW` lists:
1. **Read period.** Unkeyed, with the radio reading its sensors on its own clock: during a P2
   session (a run bit, nothing keyed) or with the measurement flag set. While `tx` bit 4 is 0
   and neither holds, the firmware reads on demand only, so a poll would measure its own period
   (fw-m2, fw/v2-m2 508e634). Poll `GET_SENSORS_RAW` at 10 per second for 60 s. Each reply gives its
   own uptime and each word's read time (0098), so a word's age at the reply is uptime minus read
   time. Read period = the largest age seen (it approaches the period from below, at 1 ms
   resolution, whatever the poll rate; A1.10 allows at most 20 replies per second per source, too
   few to see a 10 ms period from changes of the read time). Where the period is longer than the
   poll interval, the median interval between changes of the read time must agree with it within
   10 %.
2. **Response, power sensors (forward, reverse, exciter).** Keyed CW at 50 % of the cap, with a
   step of the drive from 0 to its value. The scope shows the RF envelope at the dummy load
   (channel 1) and the detector output at the ADC input (channel 2, the point named by
   HIS-11). Response = the 10–90 % rise time of channel 2 after channel 1, plus the read period
   of step 1.
3. **Response, temperature.** Keyed at the cap for 30 s from a cold PA (heat spreader within
   2 °C of ambient). Log the thermocouple and the raw temperature words every second until both
   have settled after unkey. Response = the time constant by which the sensor follows the
   thermocouple (63 %), plus the read period.
4. **Response, supply voltage and current.** Step the laboratory supply by 1 V unkeyed; response
   as in 2, with the DMM or scope on the supply terminals.
5. **Detection time.** Not measured: P-SEN-2's own detection time per sensor (board value, 0094).
   The firmware judges by time, not by a count of readings:
   - out of range: at the first reading outside the range, so within one read period;
   - missing: no reading for the detection time;
   - stuck: an unchanged word for the detection time, where a change is expected (0090).

   It acts at the first read after the detection time, so at most one read period late. fw states
   this for the build; the protocol checks that the detection time is at least the read period of
   step 1.
6. **Plausible range.** Not measured: a board fact from the sensor circuit and the ADC (HIS-11;
   0137). The operator enters it per sensor in the sensor file as two columns, `raw_low` and
   `raw_high`, from the HIS; `g7250ctl` takes them from there (section 0.6).

Checks: 3-a every response time is at most the reaction time of Table A3-2 for the limit that
uses the sensor, less the firmware's processing time; 3-b every read period is stable: over a run of at
least 59 s, the read period of each 30 s half is within 10 % of the whole run's; 3-c every
sensor has `raw_low` below `raw_high`, and every raw word logged in step 1 lies within its
sensor's range (a word outside it means a wrong range or a faulty sensor; the set is not written
until it is resolved).
Readings: per sensor and step: the poll log (read time, raw word), the scope times (µs), the
temperature log.

```
"value": {
  "sensors": [ { "kind": 0, "index": 0, "read_period_us": 0, "response_us": 0,
                 "detection_ms": 0, "raw_low": 0, "raw_high": 0 } ]
}
```

## 4. P-SEN-3: RF while not keyed

Encoding of Table P-4: threshold (mW), `t_blank` (µs), shortest CW element gap (µs). Kind: unit
or board (0094: per unit if the leakage differs per unit).

Steps:
1. **Leakage.** On the reserved bench of 0.2a (ON8ST, 2026-12-26, choice (A)): read once, unkeyed,
   with the HackRF directly at each port without the attenuator, run by the host with ON8ST
   rewiring, as `analysis/operator-instruction-p-sen-3-leakage.md` says (its preconditions and
   stop rules); that unkeyed reading counts as this step's leakage, and steps 2 to 4 use it as
   written (a band read as an upper bound, as that). The keyed reading below is then not made.
   If the keyed zero-sample leakage is higher than the unkeyed reading, the threshold and `P_rf_off` (set equal to it, step 5) sit low: then a "RF while not keyed" trip, or a 4-d fail, in the first keyed tests with a zero feed points to this choice, not to the image; it fails closed (gate review 340 N4).
   Elsewhere: measurement build, cap 5 W. On each `tx_band` entry with a maximum above 0 W (a
   0 W entry, 50 MHz until P-PWR-2, is named in the file, not keyed; as 6.2-d), at its centre, keyed with
   all-zero DUC samples at full drive for 10 s: read the leakage on the spectrum analyser
   through the attenuator (dBm, converted to mW) and 20 forward raw words. "Full drive" is the
   drive in force: under the measurement build's drive cap until the set holds P-PWR-1 (0085).
   The key is g7250ctl's (`measure pwr --key --amplitude 0 --section 4.1`, ctl's rehearsal;
   openg7250's choice (a), 2026-12-06): the all-zero samples enforced and streamed for the whole
   key, so it never ends in the TX IQ underrun (B10.5), up to 10 s per key (within 0.2's 30 s),
   with `sensors-log --label 4.1-B` beside it, and its rows go into no power file. tb's bench does
   not key it.
2. **Threshold.** The larger of: four times (6 dB above) the highest leakage of step 1 over all
   bands, and the noise of the forward word unkeyed (mean + 5 standard deviations). The data file
   names which governs.
3. **`t_blank`.** Keyed CW at the cap, then unkey. On the scope, measure the time from SEND
   released to the detector output falling below the threshold of step 2. `t_blank` is that
   time plus two read periods (P-SEN-2), rounded up to 1 ms.
4. **Shortest CW element gap.** `t_blank` plus two read periods.
5. **RF-gone decay (P-RF-3, threshold mode; 0116).** From the same unkeys as step 3, at the band
   maximum on each band: the time from the unkey to forward power below `P_rf_off`. P-RF-3's
   `t_rf_off` in mode 0 is the longest of these plus 10 % (O5), and `t_rf_off` + `t_settle` must stay
   at most 97.75 ms (B10.5; 0153). `P_rf_off` is chosen equal to the threshold of step 2, the lowest value
   0119 allows (P-SEN-3's threshold at or below `P_rf_off`; a protocol choice, O5, confirmed by ON8ST
on 2026-12-06). This step feeds
   only a later board value P-RF-3 in mode 0; the measurement build uses mode 1 (0.7, 0123). Its
   record is its own data file, `"parameter": "P-RF-3"`, `"kind": "board"`, with `value` in Table
   P-4's form (`"mode"` 0, `"p_rf_off_mw"`, `"t_rf_off_us"`) and the encoded bytes printed for the
   spec change, as for P-SEN-2. Check 4-d: `t_rf_off_us` + the `t_settle_us` in force (0.7 or the
   set) is at most 98 750.

Checks:
- 4-bands every `tx_band` entry with a maximum above 0 W has a leakage reading, and a 0 W entry
  is named, not missing (as 6.2-d); the threshold of step 2 is over the bands read;
- 4-a the threshold is at most `P_rf_off` (P-RF-3); while P-RF-3 is not set, the threshold is
  recorded and the check stays open. Open is not passed: no P-SEN-3 file passes, and none enters
  the set, before P-RF-3 is in the build. The file is then written again from the same readings
  (A3.9a item 1a);
- 4-b `t_blank` is less than `t_reset_wait` (A3.9a item 6; 2 s);
- 4-c unkeyed, with no RF, 600 s of forward words give no reading above the threshold.

Readings: per band, `leakage_dBm`, `raw_fwd_mean`, `raw_fwd_sd`, and the bias codes the build
keyed with, `bias_ch2`, `bias_ch7`, `bias_ch8` (the stored set's P-PWR-5 read when the row is
logged, 0112; null with none), for 6.1-b; per unkey, `t_send_release_us`,
`t_below_threshold_us`. Step 5's file (no raw words, so no `source`, as 0.7's): per unkey, `band_index`, `freq_hz`, `power_mw` (the band
maximum keyed), `t_unkey_us` and `t_below_p_rf_off_us` (both from the same scope trace as step 3,
µs from the trigger), `"used": true`.

```
"value": { "threshold_mw": 0, "t_blank_us": 0, "cw_gap_us": 0 }
```

## 5. P-PWR-2: limit values

Encoding of Table P-3 (0095). Kind: board (0094 (b)), so the values come from the measured unit
with a margin and go into Table P-1 by a spec change. Some fields are measured, and some are
chosen from ratings and checked here.

| Field | Source | Steps |
|-------|--------|-------|
| S1, S2 | chosen from the PA rating (HIS-12) | checked: into the SWR 2.0 and 3.0 loads at 25 % of the cap, the radio's SWR (from the P-SEN-1 constants) reads within 10 % of the wattmeter's |
| `P_min` | measured | into the SWR 2.0 load, the lowest forward power at which the SWR reads within 10 % of 2.0 on every band; `P_min` = twice that |
| T1–T4, hysteresis | chosen from the transistor ratings (HIS-12), set back by the measured offset | keyed at the cap to steady state; offset = thermocouple minus sensor reading (through P-SEN-6, 0102, once set); each threshold is set below the rating by the offset plus 5 °C |
| under-voltage `REDUCE`, `UNKEY` | measured | keyed CW at full drive on the highest and the lowest band; supply lowered from 13.8 V in 0.1 V steps, never below 11.0 V: `REDUCE` = the voltage at which the forward power falls 1 dB, plus 0.3 V; `UNKEY` = the voltage at which the second harmonic or the IMD of a two-tone rises 6 dB above its value at 13.8 V, plus 0.3 V, and at least 0.5 V below `REDUCE` |
| over-voltage value | the supply rating | 13.8 V + 15 % = 15.87 V ([G7250-MAN]); not measured above the rating |
| `P_swr`, `P_temp` | chosen from the PA rating (HIS-12) | checked: `P_swr` above `P_min` (A3.4a) |
| `P_ssb_mean` | measured | an SSB test signal (a fixed recorded speech clip, named in the data file) at a PEP within the cap; mean over PEP on a thermal (mean-reading) meter, scaled to 100 W PEP (A3.4c) |
| maximum power at 50 MHz | measured | keyed CW at 50.1 MHz, drive raised step by step under the cap, raised from 5 W to the expected rating: the power at which the second harmonic reaches −43 dBc (a protocol choice, O5) or the output compresses by 1 dB, whichever is lower, less 10 % |

Check 5-sen1, at the 50 MHz step: while P-SEN-1 has per-band sets, the forward power at 50.1 MHz
from the raw forward words, converted with the passing P-SEN-1 data file's 50 MHz set, is within
5 % of the wattmeter's at each step (as 2.3-a); if not, the step stops before the cap is raised,
and the readings go to ON8ST. When the stored set holds P-SEN-1, it is that file's `encoded`.

The 50 MHz step (0128): under the flag the cap in force at 50 MHz is the flag's cap, though the
50 MHz entry stays at 0 W until P-PWR-2. The step keys only with 50 MHz's TX filter bit confirmed
in 0.7. The spectrum analyser reads the second harmonic at every step; a step stops at −43 dBc or
at 1 dB compression, and the cap is raised only after the step below it has been read. A
persistent C-3 limit stored for 50 MHz (only 0 can be stored before P-PWR-2) keeps 50 MHz closed
under the flag too, and no C-3 write can loosen it above 0 (A1.6; T-A1-28): before protocol 5, write
no C-3 limit for 50 MHz.

Checks: 5-a the order rules of Table P-3 (S2 above S1, T1 < T2 < T3 < T4, `UNKEY` below
`REDUCE` below over-voltage, `P_swr` above `P_min`), and `UNKEY` at least 0.5 V below `REDUCE`:
a check that fails, never a rule that moves `UNKEY` (a lower `UNKEY` would let distorted output
through); 5-b each measured field (`P_min`, both under-voltage values, `P_ssb_mean`, the 50 MHz
maximum) repeats within 5 % (voltages within 0.1 V) on run 2; with no run 2, 5-b is open (not
passed); 5-c the 50 MHz entry under 0087: passes when the 50 MHz maximum is above 0, and its
detail states the AM field that follows, min(25 000, maximum / 4) mW, for the `tx_band` entry's
spec change; 5-swr in the `s1_s2` rows, `swr_radio` within 10 % of `swr_meter`; 5-temp open (not
passed) while P-SEN-6 is not set, with T1–T4 null, as 4-a waits on P-RF-3: no P-PWR-2 file passes
before P-SEN-6 (O4's raw-word route is for the measurement build's provisional limits only).

How the rows combine (fixed 2026-12-06 with ctl):
- `P_min` = 2 × the highest, over the bands, of each band's lowest `fwd_mw` whose `swr_radio` is
  within 10 % of 2.0.
- `REDUCE` and `UNKEY`: per band and signal (CW for `REDUCE` and the harmonic, two-tone for the
  IMD), stepping down, the highest `supply_mv` at which the condition holds, + 300 mV; over the
  bands the higher, since it acts sooner. The 13.8 V row of the same band and signal is the
  reference.
- The temperature offset = the largest `tc_mc` − `sensor_mc`.
- `P_ssb_mean` = `fwd_mw` × 100 000 / `pep_mw` per row, the mean over the rows of a run.
- The 50 MHz maximum: fit `fwd_mw` = *a* × `drive`^*b* over the rows at or below a quarter of the
  highest drive reached (at least three rows; the drive code's law is not assumed, a protocol
  choice, O5). In drive order, the first row where `harmonic2_dbc` reaches −43 dBc or `fwd_mw` is
  1 dB below the fit; the value is its `fwd_mw` × 0.9. If neither is reached, the highest
  `fwd_mw` × 0.9.

Readings (fixed 2026-12-06 with ctl): one row per step, `field` (`"s1_s2"`, `"p_min"`, `"temp"`,
`"uv"`, `"p_ssb_mean"`, `"max_50mhz"`), `run` (1 or 2, for 5-b), `band_index`, `freq_hz`,
`supply_mv`, `drive`, `fwd_mw` (wattmeter, mean), `pep_mw` (wattmeter, PEP; the `p_ssb_mean`
rows), `swr_meter`, `swr_radio`, `harmonic2_dbc`,
`imd_dbc` (spectrum analyser through the attenuator, 0.3), `tc_mc` (thermocouple), `sensor_raw`
(with `source`) and `sensor_mc` (once P-SEN-6 is set, else absent), `note`; each instrument in
`equipment` by role. A chosen field (S1, S2, T1–T4 before the offset, the hysteresis, `P_swr`,
`P_temp`, the over-voltage value) is a row `"field"`, `"chosen": true`, `"value"` and
`"rating_source"` (the HIS-12 rating or [G7250-MAN] it comes from; not `source`, which 0.5 keeps
for raw words), in the same file, so the value
derives from the file alone (0.5). The keyed steps run under the measurement build's caps,
raised between sessions as in 6.2; the under-voltage steps keyed with CW and with a two-tone as
DUC I&Q (0124), harmonic and IMD read per step on the spectrum analyser. Kind board: the file
prints the 60 encoded bytes of Table P-3 for the spec change, and no `SET_CALIBRATION` follows.

```
"value": {
  "s1": 0, "s2": 0, "p_min_mw": 0,
  "t1_mc": 0, "t2_mc": 0, "t3_mc": 0, "t4_mc": 0, "temperature_hysteresis_mc": 0,
  "undervoltage_unkey_mv": 0, "undervoltage_reduce_mv": 0, "overvoltage_mv": 0,
  "p_swr_mw": 0, "p_temp_mw": 0, "p_ssb_mean_mw": 0, "max_power_50mhz_mw": 0
}
```

Length 60 bytes (Table P-3). Under 0094 (a), each field becomes a calibration entry of its own
with the same name, type and rule.

## 6. TX calibration: P-PWR-5 (bias) and P-PWR-1 (drive to power)

### 6.1 P-PWR-5, bias

Kind: unit. Encoding of Table P-4: DAC codes for channels 2, 7 and 8 (3 × u16).
Steps: measurement build, cap 5 W, keyed with all-zero DUC samples on one band. Raise each bias
code from 0 in steps of 1 % of the DAC range, one channel at a time (2, then 7, then 8; the others
held at their found codes, or 0 before they are found), and read the supply current on the bench
supply's readout or the DMM (0.3). Each channel has its own target: the rise in supply current
over the current with that channel at 0, up to the quiescent current the PA's rating gives for the
device that channel biases (HIS-12; typed in by the operator as `target_ma`; O5, confirmed by
ON8ST on 2026-12-06), never above it. Between steps, the
radio is unkeyed and the new codes are written as a calibration set holding P-PWR-5 (O1; 0112,
proposed). The key is g7250ctl's (`measure pwr --key --amplitude 0 --section 6.1`, ctl's
rehearsal; openg7250's choice (a), 2026-12-06): all-zero samples enforced and streamed for the
whole key, 2 s per key, and its rows go into no power file. tb's bench does not key it.
Checks: 6.1-a per channel, the rise at the found code is within 10 % of its target; 6.1-b the
P-SEN-3 file used (protocol 4 step 1) was measured with these codes: every used leakage row
carries the same `bias_ch2`, `bias_ch7`, `bias_ch8` (protocol 4 readings), else 6.1-b stays open
and protocol 4 is run again; 6.1-c run 2, after a power
cycle, gives a current at the found codes within 10 % of run 1's.

Readings (fixed 2026-12-06 with ctl): one row per step, `run` (1, or 2 for 6.1-c), `channel` (2,
7, 8), `code` (u16), `supply_current_ma` (the bench instrument), `target_ma`, `keyed` (true),
`note`; where the radio offers it, the raw supply- or PA-current word beside it (`raw_current`,
with `source`; 0098), not used, since P-SEN-6 converts it only once set. `value`: per channel the
last code whose rise is at or below its target. `encoded` the 3 × u16 on a pass.

```
"value": { "bias_ch2": 0, "bias_ch7": 0, "bias_ch8": 0 }
```

### 6.2 P-PWR-1, drive to forward power

Kind: unit. Encoding of Table P-4: *n* sets; per set *k* points (2–32) of drive (u8, increasing)
and forward power (u32, mW, PEP).
Steps: with P-PWR-5 set, for each `tx_band` entry at its centre, key a CW carrier at drives
0, 16, 32, …, 240 and 255 (17 points), read the wattmeter during the settled key (0.5). A point the cap stops is left out.
Before P-PWR-1 exists, the flag's drive cap bounds the drive (0105 item 4): at most 25 (10 % of
full scale) at the first setting after a reset. The operator raises it only by a new flag setting
between sessions, after reading the wattmeter at the cap in force, for example 25, then 64, 128
and 255. Each sweep covers the drives up to the drive cap in force, so the 17 points are reached
over several sessions. Repeat after the cap has been raised, until each band reaches its
maximum.
A drive read more than once in a set (a repeat, or another frequency within the set) enters
`value` as the mean of its readings; `readings` keeps every step.
Checks: 6.2-a power increases with drive; 6.2-b each point (band, drive) is read on at least two
runs, and every reading is within 5 % of that point's mean (so two readings differ by at most
about 10.5 %); 6.2-d every `tx_band` entry with a maximum above 0 W has points, and a 0 W entry
(50 MHz until P-PWR-2) is named, not missing; 6.2-e the rules of Table P-4 (2 to 32 points per
set, drives increasing, 1 or `tx_band_count` sets); with one set per band (6.2-c), the 0 W
entry's set is that of the highest band measured, marked `"copied_from"` with that band's index
(as 2.3-d; a protocol choice, O5, confirmed by ON8ST on 2026-12-06), so there are
`tx_band_count` sets;
6.2-c the sets of all bands within 5 % of their mean at every point gives *n* = 1; otherwise one
set per band.

```
"value": { "sets": [ { "points": [ { "drive": 0, "power_mw": 0 } ] } ] }
```

## 7. Open points

- **O1 — Setting the bias during 6.1.** 0105 lets a measurement build arm without a complete
  set, but it does not say where its bias comes from, and with the bias at 0 (Table P-1
  placeholder) the PA gives no output. Proposed route: write a partial calibration set holding
  only P-PWR-5 with `SET_CALIBRATION` between keyed steps (A1.12: allowed outside a session,
  unarmed; bit 4 stays 0), and have the measurement build apply P-PWR-5 from an incomplete set.
  This needs a sentence in 0105, or its own decision, from ON8ST: drafted as 0112 (proposed,
  option (a)).
- **O2 — HIS facts the protocols wait for.** *N* (HIS-11), the coupler position (HIS-08), the
  ADC input point of each detector (HIS-11), the PA ratings for S1, S2, T1–T4, `P_swr`,
  `P_temp` and the quiescent current (HIS-12), and whether envelope samples reach the firmware
  (HIS-11). Each is an open question for the HIS.
- **O3 — Dependence on proposed decisions.** 0094 (b): P-SEN-2 and P-PWR-2 go into a spec
  change, not the set. Under (a) they are calibration entries, and section 5 changes as its last
  line says. 0095 and 0106: if their encodings change, the `value` forms of sections 2, 3, 4 and
  6 change with them. 0098: without `GET_SENSORS_RAW`, protocols 2 to 4 read raw words only from
  the High Priority status (owner only, power and supply only), and the temperature and current
  steps cannot run. 0105: without the measurement build, no keyed step can run (0105 Context).
- **O4 — P-SEN-6.** The PA temperature in 5 (T1–T4) needs the conversion of P-SEN-6 (0102,
  proposed). Without it, the thresholds are given in raw words, through the conservative law of
  0105 item 5.
- **O5 — Choices of this protocol for ON8ST to confirm.** Confirmed by ON8ST on 2026-12-06
  (relayed by the openg7250 session): `P_rf_off` equal to P-SEN-3's threshold (4 step 5), and the
  per-channel bias targets of 6.1, from the PA rating in HIS-12, typed in by the operator as
  `target_ma`; and a 0 W entry's per-band P-SEN-1 and P-PWR-1 sets copied from the highest band
  measured (`"copied_from"`), checked at protocol 5's 50 MHz step (2.3-d, 6.2-e, 5-sen1: the
  forward reading within 5 % of the wattmeter, else stop; ctl's rehearsal). Kept as recommended earlier (`analysis/on-answer-sheet.md` sections C and D;
  `analysis/r1.0-readiness.md` row 4): the margins (0.3 V, 5 °C, 10 %, 6 dB),
  *c2* = 50.0 (2.1), the −43 dBc harmonic level at 50 MHz, the fit tolerances (5 %, 10 %), the
  4-count idle limit of 1.2-a, the 50 ms settle time of a key (0.5), the I&Q feed each test declares while it holds PTT in the
  keyed stage (0.2), and the under-voltage sweep
  below the supply range (0.2). Still to confirm: the 50 MHz compression judged against a fit of
  the low-drive rows (5). None is taken from a source; each is a bench choice.
- **O6 — P-SEN-5's sets.** Table P-4 (0106) gives P-SEN-5 "per set" values, and "per set" there
  means one set per `tx_band` entry, which does not fit a receive level. ctl proposes sets by
  receive frequency range: `{sets: [{start_hz, stop_hz, level_fs_cdbm}]}`, one `measure rxlevel`
  run per range, with the level at ADC full scale in 0.01 dBm. 0106 point 5 now proposes this form
  (amended before acceptance, 2026-12-01), for ON8ST. P-SEN-5 is level 2 (part C) and outside the freeze rule under 0096, so
  it has no protocol in this file. ctl uses that form provisionally.
- **O7 — Exciter power.** The exciter word measures before the PA, so no instrument of 0.3 is a
  reference for it, and P-SEN-1 leaves it unfilled (2.3). The HIS question: is there a point
  where exciter power can be measured (HIS-11)?
