# First radio session: runbook (mid-December)

The order of work with g7250ctl for the first session with the open firmware on the radio. Each
phase is one page with the same headings:
- **Set-up:** what the bench needs ([HIS] HIS 90 and the spec are the sources; nothing here adds
  to them).
- **Command.**
- **Pass** and **STOP:** what each looks like.
- **Save:** what to keep.
- **Way back.**

OPERATOR.md and CALIBRATION.md apply throughout. On any STOP, stop the phase, save what was
printed, and decide with ON8ST before going on.

**For the whole session.**
- Every phase runs in RX, with a dummy load on **both** ANT1 and ANT2, except where a phase puts
  the signal generator on one port through its attenuator (phases 4 and 4a, the
  signal-generator rule of [HIS] HIS 90); the other port keeps its dummy load. Which port is
  selected, and the ATU latches after a reset, are not known ([HIS] HIS 90, "Safe order").
- **Dummy loads (measurement-protocols.md 0.2, 0.3):** a HackRF SDR behind a 60 dB attenuator
  counts as a dummy load with a receiver connected, when the attenuator is 50 ohm and rated as
  the dummy load would be for the cap in force (at 100 W, +50 dBm, the SDR sees -10 dBm).
- No PTT, keys or CAT transmit command outside step 1a (the factory firmware, protocol 1.4, on
  ON8ST's go) and phase 6.
- Keep every output: make one folder for the session and run each command with `| tee FILE`.
- Before phase 1, `g7250ctl net-check ADDR` (read only) must say "it can open a P2 session".
  If it says this host is outside the radio's subnet, the run cannot start from here: move
  this host onto the radio's link (B11.15).
- Before phase 1, `g7250ctl preflight HOST` (read only) shows the radio's identity and build,
  the record's tx bits, DDC0 rates, status words and TX ranges, the calibration set, the
  session and safety state, and which protocols can start now and why not. Every keyed protocol
  shows "waits on step 3b" until step 3b's file is named with `--rf-path FILE` and fw's
  "measurement build:" start lines in the log show its values (after the build with them is
  flashed and started). The log ring holds about 80 entries: after a long keyed run the start
  lines may be gone, and `--rf-path` then waits on 3b until the radio is restarted (preflight
  says so). With a P-RF-2 in the stored set, preflight names its `t_settle` as the one in force. After step 5 (the ATU latches, 0127), every keyed protocol also
  waits on the power-off rule. If the log shows a latch write since the last "start after
  power-on", only removing DC power clears it. Otherwise give `--dc-removed`, your word that DC
  power was removed since step 5. A "note:" line is
  something the radio cannot show (a test or measurement build, a value from fw or the HIS): check it on the
  bench.
- Before phase 1, keep the radio's state:
  - `g7250ctl info ADDR`;
  - `g7250ctl logs ADDR`;
  - `g7250ctl calibration save ADDR --out start-set.txt`.
- **Out of scope:** the first install of the open firmware (drill F1, [HIS] HIS 90 steps 1-4)
  and the factory-firmware captures come before this runbook: P-RX-2 (step 1, Annex P "P-RX-2
  route") and, on ON8ST's go, the keyed capture of step 1a (protocol 1.4). Step 1a's files are
  hardware facts for the HIS: they go to the RE side through the gate, and ctl never reads
  them.

- **Rehearsal before the day:** `cargo test --test radio_day` runs the measure commands in the
  protocols' order against a fake radio on a fake bench, with the operator's inputs typed at
  the prompts, and checks that the P-RX-2, P-SEN-1 and P-PWR-1 data files come out with verdict
  "pass". `G7250_RADIO_DAY_DIR=DIR` keeps the day's files in DIR (a new folder). It shows the
  commands, prompts and files work together; it says nothing about the radio.

---

## The radio day, end to end (measurement-protocols.md 0.1 and 0.2)

One folder per day (DAYDIR); every command runs in it with `| tee FILE`. HOST is the radio,
ADDR its management address, F the secret file (kept outside DAYDIR: `report day` leaves a
secret out, but it never belongs in the folder). No file in DAYDIR may hold the home folder's
path: `report day` refuses the whole folder if one does. A log that records its command lines
must name F, and any other file outside DAYDIR, by a relative path. Each step starts only after the one before it
passed; the cap of 0105 item 4 is raised only after the step before it passed (0.1).

**Step 3b gates every keyed step** (spec step 0, 0.7; 0123). No keyed step (4 to 10, and the keyed
parts of 9), and none of tb's keyed tests, starts before step 3b has passed and its values run in
the measurement build on the radio. Until then the measurement build keys nothing (Annex P
"Measurement build"), and it keys nothing until it also holds the HIS pin facts: step 3c's build. A band whose filter bit step 3b did not confirm stays not keyable: leave it
out of every `--freq` of the keyed steps.

| # | Step (protocol) | RF | Build | g7250ctl | RUNBOOK |
|---|---|---|---|---|---|
| 0 | Preflight | none | the day's | `preflight HOST`, then `info`, `logs`, `calibration save ADDR --out start-set.txt` | above |
| 0a | First power-up check | none | the day's | `check HOST` | phase 1 |
| 1 | P-RX-2 capture (1.1) | none from the radio | factory firmware | none: the logic analyser; the capture CSV for step 2 | out of scope |
| 1a | Factory-firmware TX capture (1.4), on ON8ST's go | keyed through the controller at its lowest power into a dummy load, under 0.2's rules (wattmeter, operator at the bench, at most 30 s) | factory firmware | none: a passive capture of the signals 1.4 names (the rear SEND contact at high impedance). Hardware facts only: the files go to the RE side for the HIS, through the gate; no data file of 0.5, no set entry, and ctl never reads them | out of scope |
| 2 | P-RX-2 confirmation, T-B6-28 (1.2, 1.3) | receive only | test build | `measure rx` twice (the second after a power cycle, `--compare`), then `measure rx1-file` | phase 4 |
| 2a | DDC0 rate and receive levels | receive only | with P-RX-2 | `p2 rate HOST`, `measure rxlevel` | phases 2, 4a |
| 3 | P-SEN-1 supply constant (2.2) | none | measurement or release | `measure supply HOST --out supply.csv`, then `measure sen1-file HOST --meta meta.txt --supply supply.csv --out-dir 2.2-check` (fails until step 7: no power readings) | phase 3a |
| 3a | Dry run of the keyed steps | none | measurement | `measure pwr` without `--key`, then each keyed line of steps 6 to 8 with `--dry-run` added | phase 5 |
| 3b | Unkeyed RF-path checks (spec step 0, 0.7; 0123): the filter bit per band, relay settle, guard time; then fw builds the values into the measurement build, which is flashed | none: relays driven unkeyed, no drive, bias 0 | measurement, flag cleared | `measure rfpath HOST --step filter`, then `--step settle` (`RF_PATH_TEST`, 0125; each first with `--dry-run`), with the generator and the scope; then `--step atu` (the ATU latches, 0127; DC power removed after it, before any keyed step) and `--step send` (a passive probe on SEND); then `--step record --out-dir 3b` | phase 5a |
| 3c | The keying build (spec 0.1 "Builds and flashes", 1ed05ef): fw builds 3b's values and the HIS pin facts (E-PINS: SEND, the chain B TX bits, the transmit enable, PA10; and P-TX-1), from the cleared HIS that step 1a feeds through the RE side, into one measurement build. If the cleared HIS is in before 3b's reflash, that one build serves both. It is flashed by SWD into the running slot, never installed as an update (a trial is never confirmed; checklist 4.5, 6474bfd); then the gates of the first key | none | measurement, flag cleared | Before the flash `preflight HOST --flash-before flash.txt` (the running slot, no trial, no staging; exit 1: do not flash); after the reset `preflight HOST --flash-after flash.txt --rf-path 3b/FILE`: the same slot, discovery byte 23 non-zero and fw's "measurement build:" start lines (the proof a measurement build runs, 0105 addendum; no version string ends in `-measure`), which `--rf-path` checks against 3b's P-RF-2, P-RF-3 and chain A bits. That the build holds the pin facts is fw's word on the build. Then P-SYS-1 shown or mitigated (0093) and ON8ST's go for keying (E-GO). An `RF_PATH_TEST` of 5 bytes after 3c's flash still needs DC power removed before step 4 (0127) | phase 6 |
| 4 | P-PWR-5 bias (6.1) | keyed, zero I&Q | measurement, cap 5 W | `measure pwr --key --measurement --section 6.1 --amplitude 0 --drive N --key-ms 2000` (N the drive cap in force; 2 s keys; the other options as phase 6's command), with `calibration add --entry P-PWR-5=...` between keyed steps (a measurement build keys with the stored P-PWR-5, 0112); the bench current per step typed into `bias.csv`; `measure pwr5-file` after step 5, with `--psen3` (6.1-b) | phase 6 |
| 5 | P-SEN-3 leakage (4) | keyed, zero I&Q | measurement, cap 5 W | `measure sensors-log --out p-sen-3.csv --label 4.1-B` beside each band's key (`measure pwr --key --measurement --section 4.1 --amplitude 0 --drive N --key-ms 10000`, N the drive cap in force; the other options as phase 6's command), `--label 4.2` unkeyed, `--label 4.3 --seconds 600`, each after the first with `--append`; the analyser and scope readings typed into their files; step 5's decays per unkey into `measure rf3-file` (P-RF-3 mode 0, board) | phase 6 |
| 6 | P-PWR-1 and P-SEN-1 power to 5 W (6.2, 2.3) | keyed | measurement, cap 5 W | `measure pwr --key --measurement --power-limit-mw 5000 --drive-cap 25 --meter --section 6.2` twice, and `--section 2.3` (five `--drive` points per band, 2.3-d) | phase 6 |
| 7 | Detector kind, reverse power (2.4, 2.5) | keyed | measurement | `measure pwr --key --measurement --section 2.4-cw`, `--section 2.4-two_tone --signal two-tone`, `--section 2.5 --load-ohm 25`, `--load-ohm 100` | phase 6 |
| 8 | P-PWR-1 and P-SEN-1 to the band maximum (6.2, 2.3) | keyed | measurement, cap raised step by step | step 6 again at each cap, `--power-limit-mw` and `--drive-cap` the caps in force | phase 6 |
| 9 | P-SEN-2 (3) | step 1 unkeyed in a session; 2 to 4 keyed | measurement | `p2 session HOST --seconds 70` beside `measure sensors-log --label 3.1`; the scope times and fw's detection times typed into the sensor file | phases 3, 6 |
| 10 | P-PWR-2 (5) | keyed | measurement, caps raised between sessions as in 6.2 | `measure pwr --key --measurement --section 5` (CW; the `P_min` sweep into the SWR 2.0 load, `--load-ohm 100`; and `--signal two-tone` for the under-voltage IMD; the 50 MHz step at 50.1 MHz with `--rf-path` (0128) and `--psen1` (5-sen1: the radio's forward reading within 5 % of the wattmeter at each step), the harmonic read on the analyser at every step), each step's readings typed into `limits.csv` with the chosen fields; then `measure pwr2-file` (a board value, 0094 (b): Table P-3's bytes for the spec change) | phase 6 |
| 11 | The data files | none | - | `measure sen1-file --supply ... --power ...` (all 2.3 to 2.5 files), `measure pwr1-file --sweep ...` (all 6.2 files), `measure sen2-file`, then `measure sen3-file` (it needs the P-SEN-1 and P-SEN-2 files), `measure rf3-file`, `measure pwr5-file --psen3 ...` (again, now with protocol 4's file), `measure pwr2-file` | phases 3a, 6 |
| 12 | Check and pack | none | - | `measure check DAYDIR/*.json` (each "ok"), then `report day DAYDIR` | end of the session |

Every keyed line above is short for phase 6's command: `--measurement` (the radio day keys a
measurement build, whose record tx bit 4 is 0), `--power-limit-mw` and `--drive-cap` (the caps in
force), `--meter`, `--secret-file F`, `--out`, `--freq` and `--drive`. Without `--power-limit-mw`,
`--drive-cap` or `--meter` the tool refuses before it sends anything (exit 2); without
`--measurement` it refuses the key, since tx bit 4 is 0.

**Stop rules for every keyed step (0.2, 0105 item 6, 0109).** Stop the step, and decide with
ON8ST before going on, unless every one of these holds:
- a dummy load rated for the cap in force on the antenna port in use, a dummy load on the
  other, no antenna. A HackRF SDR behind a 60 dB attenuator counts as a dummy load with a
  receiver connected (0.2, 0.3), when the attenuator is 50 ohm and rated as the dummy load would
  be for the cap in force (at 100 W, +50 dBm, the SDR sees -10 dBm);
- the wattmeter in line, read for every keyed step (`--meter`: the drive rises only after the
  reading), and the operator at the bench;
- the measurement build's provisional limits in force. No step raises a limit to make a
  reading. `--power-limit-mw` is at most the cap in force.
- the supply within 13.8 V ± 15 %, never above 15.87 V (the 2.2 settings end at 15.8 V);
- at most 30 s of continuous TX per step. `measure pwr` keys at most 2 s a step (`--key-ms`).
- the PA temperature between keyed steps: `measure pwr --key` asks the heat spreader's
  thermometer before the first key and with every wattmeter reading (`pa_C=`), and stops
  outside -10 to 60 °C (the testbench's limits). It also logs the uncalibrated PA temperature
  registers (the telemetry columns).
- zero I&Q while a test holds PTT without samples of its own (0.2, provisional): only in the
  keyed stage, as the bench feeds it. g7250ctl always sends its own samples (CW, two-tone, or
  `--amplitude 0` for exactly zero).

`measure pwr` stops by itself (exit 1, "STOP:" on the row) on:
- a fault or a limit trip;
- the PA thermometer above 60 °C;
- a key the radio ended itself;
- the arm lost;
- SWR above 2 into 50 ohm on the wattmeter;
- `q` at the prompt.
At the band limit it skips the higher drives of that frequency. Any of these is a stop of the
step.

**With the testbench's radio-day: one sequence.** As agreed with tb on 2026-12-01 (cross-check
of tb/v1.1 71b487f against ctl/main 0161088; tb's stage changes follow openg7250's go). One
command at a time, never two processes against the radio; each tool ends its own P2 session.
Both write into DAYDIR (tb with `-o DAYDIR/tb`), so `report day DAYDIR` holds the whole day.
1. ctl: `preflight HOST`, the start state, `check HOST`.
2. tb stage 1 (no RF): the drill with keying refused, then the needs-radio tests without a TX
   part.
3. ctl: protocol 1.2 is ctl's alone, and tb's T-B6-28 writes nothing.
   1. `measure rx` twice (the second after a power cycle, `--compare`);
   2. `measure rx1-file`, verdict pass;
   3. a third `measure rx --keep`, which writes and keeps the P-RX-2 set.
4. tb stage 2: the "rx kept" confirmation, then T-B6-28 as a test on the kept set, then the
   other B6 tests (the generator with its known tone for T-B6-11 and -12).
5. ctl: `p2 rate`, `measure rxlevel`, and the supply step 2.2 (`measure supply`); tb confirms
   "ctl's supply step 2.2 done" at the start of stage 3.
5a. Step 3b (spec step 0, 0.7), with no keying by either tool: the RF-path checks, the record,
   then the measurement build with the values built in, flashed.
5b. Step 3c: the keying build (3b's values, E-PINS and P-TX-1 from the cleared HIS), flashed by
   SWD into the running slot; then preflight, P-SYS-1 (0093) and E-GO. tb's stage 3 starts
   after it.
6. tb stage 3 (measurement build with the 0.7 values, 5 W cap):
   1. the drill at 5 W;
   2. the bias (P-PWR-5, `calibration add`; tb confirms it);
   3. ctl's keyed sweeps 6 and 7 at 5 W, then `sen1-file`, `pwr1-file` and `measure check`, and
      the entries written with `calibration add`; tb confirms "P-SEN-1 and P-PWR-1 written";
   4. then tb's keyed tests, one at a time, with the PA temperature after each.
   - For tb's RF-path tests on the radio (the scope stands in for the model's rf.log), the
     operator exports each trigger's capture as CSV, then `g7250ctl capture --map scope-map.txt
     --test ID --scope 0=t0.csv --scope 1=t1.csv --into readings.json --out readings-ID.json`.
     That file is tb's `--readings` for the test. A trigger left out (exit 1) makes the bench
     name the rest of the test a part: fix the map's decode table from what the scope shows,
     with its source, then run it again.
7. The cap raised, between sessions (step 8): ctl's sweeps again first at the new cap, then
   tb's keyed tests at it.
8. tb stage 4 (keyed conformance, counted) only on a release build with record tx bit 4 = 1.
9. ctl: `measure check DAYDIR/*.json`, then `report day DAYDIR`.

**The drive before P-PWR-1** (0105 item 4 as accepted, with the drive-cap byte of spec a321d95;
protocol 6.2).
- It is a cap, set with the measurement flag together with the power cap: at most 25 (10 % of
  full scale) at the first setting after a reset.
- It may be raised only between sessions, after the wattmeter has been read at the cap in
  force (for example 25, 64, 128, 255).
- The radio keys at the lower of the drive asked and the drive cap. So each 6.2 sweep covers
  the drives up to the cap in force only, and the upper points of P-PWR-1 come over several
  sessions.
- `measure pwr --key` needs `--drive-cap N`, the cap in force, and refuses any `--drive` above
  it. A drive above the cap would be keyed at the cap, and its reading would belong to another
  drive.

**The logging of steps 4, 5, 9 and 10** (spec a4bceb42, 5f440ce2, e80c863a; fixed with ctl on
2026-12-06):
- step 4 (P-PWR-5, 6.1): `measure pwr5-file` from the typed bench rows. Its 6.1-b needs protocol
  4's file logged with the found codes (`sensors-log` records them on step 1 rows), so it is
  written again after step 5;
- step 5 (P-SEN-3, 4): `measure sensors-log` and `measure sen3-file`. Step 5 of the protocol, the
  RF-gone decay of 0116, uses `measure rf3-file`: P-RF-3 in mode 0, a board value for a later
  build;
- step 9 (P-SEN-2, 3): `measure sensors-log` and `measure sen2-file`;
- step 10 (P-PWR-2, 5): `measure pwr --key --section 5`, then `measure pwr2-file`. Its T1-T4, and
  so its bytes, wait on P-SEN-6 (O4).

---

## Phase 1: check (first power-up)

- **Set-up:** the bench rules above. The radio is on the bench LAN at 100 Mbit/s (B5.8).
- **Command:** `g7250ctl check HOST`
- **Pass:** "check passed: no STOP". The notes on the secret, TX calibrated and the reset cause
  are expected on a first power-up.
- **STOP:** any STOP line, in particular:
  - the update state rolled back;
  - SAFETY_STATE not 0, or a FAULT_CODE;
  - a link below 100 Mbit/s;
  - WATCHDOG_STATE not 3;
  - the arm not refused with NOT_CALIBRATED, or accepted (the check disarms at once).
- **A rate STOP is repeated once before it counts.** "N status packets in 2 s" outside 30-50
  can come from a busy host (or an emulator on it): the line then gives the session's timeline
  (the first and last status packet after the run packet, the longest gap, the window's end) and
  names the host's load. Run the check once more; only a second STOP on the rate counts. Note
  both lines.
- **Save:** the check output, `g7250ctl logs ADDR` and `g7250ctl stats ADDR` (or
  `g7250ctl report HOST --tar`, which holds all three).
- **Way back:** nothing changes. The check reads, runs a receive session, and tries an arm that
  must be refused.

---

## Phase 2: DDC0 packet rate (T-B6-08)

- **Set-up:** as phase 1. DDC0 must be offered; until P-RX-2 is set, it is not (B6.1).
- **Command:** `g7250ctl p2 rate HOST --seconds 10`
- **Pass:** one pass line per offered rate: the packet rate within the tolerance of rate / 238
  per second, no lost packet, no reorder, 238 samples per packet.
- **STOP:** "DDC0 is not offered" (expected before P-RX-2: go to phase 3, and run this phase
  again after phase 4), or a STOP line for a rate. A rate STOP is repeated once before it
  counts, as in phase 1: the line after it names the host's load.
- **Save:** the output.
- **Way back:** nothing changes (a receive session only).

---

## Phase 3: sensors (P-SEN-1, P-SEN-2, P-SEN-5)

- **Set-up:** as phase 1, plus the reference instruments for the values you log: a supply meter
  at the power input, a thermometer at the PA. RX only, so the power detectors read their idle
  values.
- **Command:** `g7250ctl measure sen HOST --out sen.csv --ref supply_v --ref temp_c`. At each
  point, type the label and what the instruments show, for example `cold supply_v=13.80
  temp_c=21.5`.
- **Pass:** one CSV row per point, with status packets counted. The raw PA temperature and
  current words come from `GET_SENSORS_RAW` (0098): `g7250ctl sensors raw ADDR`, or `measure
  sensors-log` below.
- **P-SEN-2 step 1** (protocol 3, read periods; unkeyed, but the radio must read on its own
  clock, so in a P2 session):
  `g7250ctl p2 session HOST --seconds 70` in one window, and in another
  `g7250ctl measure sensors-log HOST --out p-sen-2-3.1.csv --label 3.1 --rate 10 --seconds 60`.
  The data file follows in phase 6 with the keyed steps 2 to 4 (`measure sen2-file`).
- **STOP:** no status packets, or registers that do not answer. The tool ends with an error and
  writes no row for that point.
- **Save:** sen.csv, with the instrument types and serials written next to it.
- **Way back:** nothing changes. The logger writes nothing to the radio.

---

## Phase 3a: supply constant (P-SEN-1 step 2.2)

- **Set-up:** as phase 1, with no RF. The bench supply must be adjustable from 11.8 to 15.8 V,
  with a DMM at the power input (measurement-protocols.md 2.2).
- **Command:** `g7250ctl measure supply HOST --out supply.csv`. At each of 11.8, 12.5, 13.2,
  13.8, 14.5, 15.2 and 15.8 V, set the supply, let it settle, then type for example `s1
  supply_set_mV=11800 dmm_mV=11795`.
- **Pass:** seven rows with words 20, and raw_max - raw_min at most 4 at each (2.2-b). The
  data file below then shows 2.2-a (each point within 1 % or 50 mV of the DMM) and 2.2-c
  (seven points).
- **STOP:**
  - fewer than 20 words at a point (no status packets);
  - a raw word that does not follow the supply.
  Stop and decide with ON8ST before going on.
- **Save:** supply.csv, the output, and the DMM type, serial and calibration date. Also write
  the meta file for the data file now (operator, serial, the DMM as `equipment`).
- **Data file:** `g7250ctl measure sen1-file HOST --meta meta.txt --supply supply.csv
  --n-divisor N --coupler C --out-dir 2.2-check`, with N and C from the HIS (HIS-11, HIS-08).
  Before the keyed steps 2.3 to 2.5 (0105) the verdict is "fail" (2.3-a: no power readings);
  the checks 2.2-a to 2.2-c show whether the supply part holds. Without N from the HIS, 2.1-N
  fails as well. Once the keyed steps are logged, run it again with `--power` and `--out-dir .`.
  The file is named after the run's start (measurement-protocols.md 0.5) and is never
  overwritten, so the same run written again needs another folder. `report day` lists both,
  the check under 2.2-check/.
- **Way back:** nothing changes. The logger writes nothing to the radio; the data file is
  written only to the folder.

---

## Phase 4: receive check of the P-RX-2 candidate (T-B6-28)

- **Set-up:**
  - The candidate build (a test build that takes a candidate P-RX-2 entry, T-B6-28).
  - The candidate parameter file from the capture.
  - A signal generator under the signal-generator rule of [HIS] HIS 90: through an attenuator
    rated for the radio's full transmit power, or a reverse-power-protected generator; a dummy
    load on the other port; no PTT, keys or CAT transmit.
  - The secret file.
- **Command:** `g7250ctl measure rx HOST --secret-file F --params cand.txt --f0 HZ --backup
  rx-backup.txt --result rx-1.txt --meter --rf-off-mw MW`, with a power meter on the
  dummy-load port. `--rf-off-mw` is the bench's limit until `P_rf_off` is set (P-RF-3). Then, after a power cycle, the same command with `--compare
  rx-1.txt` and a new `--backup` and `--result`.
- **Pass:** "T-B6-28 on this run: PASS", and after the power cycle the repeat lines ok. Only then
  run again with `--keep` to keep the candidate (Annex P: written only with values that passed).
- **STOP:**
  - an offset, image or level line that FAILs;
  - "1.2-a ... FAIL": the forward word rose more than 4 counts above idle, the wattmeter
    read above the limit, or TX_STATE showed keyed. Writing the frame must key nothing
    (protocol 1.2-a). SEND released is checked on the bench (HIS 90), not by the tool;
  - status 48 (a product build: no candidate route), or "the FPGA bus gate is closed" (DDC0
    needs P-RX-2 and the FPGA bus permit on fw/v2).
- **Save:** the backup, result and output files, the parameter file, and the capture CSV of the
  P-RX-2 route.
- **Data file:** after both runs, `g7250ctl measure rx1-file HOST --meta meta.txt --params
  cand.txt --capture capture.csv --run1 rx-1.txt --run2 rx-2.txt --out-dir .`
  (measurement-protocols.md 1.3). Keep it only with verdict "pass"; Annex P writes the candidate
  only with values that passed.
- **Way back:** the candidate is in RAM only, and the stored set is never written without `--keep`. `g7250ctl restart ADDR --secret-file F` ends a candidate. After a `--keep`, run
  `g7250ctl calibration restore ADDR --secret-file F --from rx-backup.txt --backup FILE2`.

---

## Phase 4a: receive levels at known input levels (P-RX-2 level per rate, P-SEN-5)

- **Set-up:**
  - DDC0 offered: after phase 4 passed (the candidate kept), or on a build with P-RX-2 set.
  - The signal generator under the signal-generator rule of [HIS] HIS 90, as in phase 4, with
    its level at the antenna port known (the attenuator's value taken off); a dummy load on the
    other port; no PTT, keys or CAT transmit.
  - A points file, or type the points: `LABEL dbm=VALUE hz=VALUE` for each level, from about
    -120 dBm up in 10 dB steps, and one `LABEL off` with the generator off.
- **Command:** `g7250ctl measure rxlevel HOST --out rxlevel.csv --f0 HZ --iq rxlevel-iq`, with
  the generator at F0 + 1 kHz or so (outside the 50 Hz around the centre).
- **Dry run first, on an emulator:** the same command with `--port-offset N` and `--points
  FILE` against emu's instance, asked for through the coordinator. Without P-RX-2 it stops at
  "DDC0 is not offered" (exit 1) before the CSV is made; with a model that offers DDC0 it
  writes one row per point and rate.
- **Pass:** one row per point and rate, packets_lost 0, `offset_ok` 1 on every row with the
  generator on, and in the summary per rate a level at ADC full scale whose spread is small
  over the levels below the overload.
- **STOP:**
  - "DDC0 does not run at N ksps" with a reason;
  - packets lost, or fewer samples than asked. The tool sets the rate and the frequency 300 ms
    before each capture, so no command falls inside one, and every skip there is a loss. When
    the point's line ends with "(N sequence gaps (M numbers skipped), L late, R counter
    restarts, K overrun flags (byte 30 bit 0))", note it: K above 0 is the radio's own
    overrun (B11.7); K 0 with a gap is a loss on the way (host load, the link). The samples
    analysed are contiguous either way: a skip starts the capture block again;
  - a row with the generator on whose tone is not at the generator's offset (`offset_ok` 0:
    spectrum inverted or the wrong tuning word; go back to phase 4);
  - TX_STATE keyed (not expected: the tool never arms).
- **Save:** rxlevel.csv, the rxlevel-iq folder, the output, the points file, and the generator
  and attenuator types and serials with the attenuator's measured value.
- **Way back:** nothing changes. The tool runs a receive session and writes nothing to the radio.

---

## Phase 5: power sweep, dry run (P-PWR-2)

- **Set-up:** as phase 1. Nothing is keyed.
- **Command:** `g7250ctl measure pwr HOST --out pwr-dry.csv --freq HZ --drive N`, one `--freq`
  per band to cover and the drive levels of the later keyed steps. Add `--meter` to practise
  the wattmeter prompt: in a dry run the reading should be 0.
- **Rehearse each keyed line:** the command of phase 6 for each sweep of steps 6 to 8, exactly
  as it will run, with `--dry-run` added. Every check of the keyed command runs: the 0105 caps,
  the record and its bands, the session limits in force, the arm, and the wattmeter lines.
  But the measurement flag is not set, PTT is never pressed, and the rows are written as section
  "dry", so no data file takes them. A usage or limit refusal here is the one the keyed run
  would give.
- **Pass:** one row per step with keyed_ms 0, TX_STATE not keyed, and the arm refused with
  NOT_CALIBRATED (shown at the start); with `--dry-run`, "dry run of the keyed sweep, nothing
  keyed, no flag set".
- **STOP:**
  - "outside every TX range";
  - an arm that is not refused;
  - TX_STATE keyed in any row;
  - a "STOP:" line (a fault read after a step).
- **Save:** pwr-dry.csv and the output.
- **Way back:** the session limits return to the persistent values at the session end (the
  note under Table B8-2). Nothing else changes.

---

## Phase 5a: unkeyed RF-path checks (spec step 0, protocol 0.7; 0123)

Step 3b of the radio day. It gates every keyed step: phase 6 and tb's keyed tests start only
after it has passed and its values run in the measurement build on the radio.
- **Set-up:**
  - the measurement build with its flag cleared (`measure flag --clear`), no P2 session open;
    nothing keyed, no drive, the PA bias at 0;
  - dummy loads on both antenna ports, no antenna, nothing on the rear SEND, TUNER and ALC
    contacts (one T/R line is likely SEND; 0125). The one exception is step 6 (0127): a passive
    probe on SEND;
  - a signal generator at a low level and the receive path or a power meter (check 1); a scope
    on the relay lines, and on a relay contact where it can be reached (check 2).
- **Checks** (0.7):
  1. **Chain A TX filter bit per band.** For each `tx_band` entry, the chain A frame with one of
     bits 0 to 6 set and bit 7 clear. Note the relay that clicks. Then sweep the generator through
     the selected filter, unkeyed: the passband's upper edge names the band the bit serves (HIS
     85: one low-pass filter per bit, seven bands, HF to 6 m). Record the bit each band uses.
  2. **Relay settle time.** On the scope, over a change between each pair of adjacent bands and
     between the RX and TX states (the T/R lines and chain A bit 7): the longest time from the
     command to a stable contact. The provisional `t_settle` is that time + 10 %.
  3. **Guard time.** The provisional `t_rf_off` = 97.75 ms − the provisional `t_settle` (P-RF-3
     mode 1).
  4. (Step 5, 0127.) **The ATU and antenna latches**, after checks 1 to 3: per latch bit, the
     relay that clicks and, for PD13 bits 4-5, the antenna port that connects. These are hardware
     facts for the HIS, not values.
  5. (Step 6, 0127.) **The SEND contact:** which T/R line the rear SEND follows.
- **How the frame and the T/R lines are driven unkeyed:** `RF_PATH_TEST` (0x0071, 0125), an
  authenticated command of the measurement build only. It sets one test state, the chain A frame
  and the T/R state, with the PA DAC held in reset (no drive, no bias). The state ends after 2 s
  unless renewed, on frame 0 with T/R 0, and on any session, fault, reset or other management
  request except `GET_CHALLENGE` and the reads. The radio refuses it in a P2 session (57),
  armed or keyed (50), updating (58), and under the measurement flag (48). Its 5-byte form
  (0127, T/R 0 only) also writes the ATU latches PD13, PG2 and PG5. No safe latch value is
  known, so none is restored.
- **Check 1:** `g7250ctl measure rfpath HOST --step filter --rows rf-path.csv --secret-file F`
  (`--band N` for some bands only). Run it with `--dry-run` first: it prints every command and
  sends nothing. For each band and each bit 0 to 6, it selects the bit (T/R 0), renewed every
  second while you listen and sweep. Type the relay you heard (empty: none). If one clicked, type
  the edge in Hz, 3 dB below the passband level (empty: none). Each answer becomes a `0.7-1` row
  of `rf-path.csv`. `q` stops.
- **Check 2:** `g7250ctl measure rfpath HOST --step settle --rows rf-path.csv --secret-file F`,
  first with `--dry-run`. From check 1's confirmed bits: each change between adjacent confirmed
  bands whose bits differ (two bands on one filter bit move no relay), then receive to transmit (chain A bit 7 and T/R 1) and back. For each change it sets the
  first state; arm the scope and press Enter; it sets the second and prints both uptimes from the
  replies, to align the scope. Type the time from the command to a stable contact in whole µs
  (empty: skip). Each becomes a `0.7-2` row.
- **Step 5, the latches:** `g7250ctl measure rfpath HOST --step atu --rows rf-path.csv
  --secret-file F`, first with `--dry-run`, after checks 1 to 3.
  - It sends a reference with all three latches at 0. Type the relays that changed at it (the
    power-on state; empty: none); this is the first `0.7-4` row, with latch "all". Then, for each
    latch and bit, it sets that bit alone and sets all three back to 0, so that each command
    changes one bit only (frame 0, T/R 0).
  - At each set, type the relay you heard (empty: none). For PD13 bits 4-5, also type the antenna
    port that connects: ANT1, ANT2 or none (an ohmmeter, or the generator through the receive
    path as in check 1). Each set becomes a `0.7-4` row.
  - **After step 5 the radio refuses every arm until the next start, and DC power is removed
    before any keyed step** (0127; the operator's rule, since no register can prove it).
    `preflight HOST --rf-path 3b/FILE --dc-removed` then says the keyed protocols can start. It
    still refuses while the log shows a latch write since the last power-on start.
- **Step 6, SEND:** a passive probe of 1 MΩ or more on the rear SEND contact against the chassis,
  with nothing else connected; TUNER and ALC stay free. `g7250ctl measure rfpath HOST --step send
  --rows rf-path.csv --secret-file F`, first with `--dry-run`.
  - It holds check 2's receive state, then its transmit state, on the first confirmed band (no
    latch written). Type the SEND level at each in whole mV, then whether a pull-up was used.
  - Only if the passive reading shows no change, run it again with a pull-up of at least 10 kΩ to
    at most 5 V from a bench supply: answer true and type the resistor and voltage.
  - Last, type the T/R line SEND follows: PF4, PF6, PC7, PH11, or empty for none. Each run is a
    `0.7-5` row.
- Every step always ends with frame 0, T/R 0 in the 2-byte form. A row can also be typed into
  `rf-path.csv` by hand (columns `check,band_index,bit,relay_clicked,edge_hz,from,to,settle_us,
  latch,antenna_port,send_line,send_mv_rx,send_mv_tx,pull_up,note`; a file of the first eight
  columns still serves checks 1-3).
- **Record:** `g7250ctl measure rfpath HOST --step record --rows rf-path.csv --meta meta.txt
  --check1-method receive_path --out-dir 3b` (`power_meter` if check 1 used one). Run it with
  `--dry-run` first: the checks and the value are printed and nothing is written. It reads the
  record's bands and the unit, and writes nothing to the radio.
  - Check 2 must have timed every change of step 2 (adjacent confirmed bands on different
    bits, rx to tx, tx to rx); one missing fails `0.7-2`, and the verdict needs `0.7-2`, `0.7-3`
    and a confirmed band.
  - A bit is confirmed for a band when a relay clicked for it and its edge is at or above the
    band's stop and below twice its start; of several, the lowest edge. A band with none is
    listed as not keyable.
  - `t_settle` = the longest settle × 1.1 rounded up; `t_rf_off` = 97 750 µs − `t_settle` (0153).
  - On a pass it prints P-RF-2 and P-RF-3 as bytes for fw's build, and the bit per band. Check
    the file with `measure check`.
  - The `0.7-4` and `0.7-5` rows go into the file as readings only. They are not in the value or
    the bytes, and no check judges them. They are hardware facts: the file goes to the RE side for
    the HIS, through the gate, and P-ATU-1 and P-ANT-1 are fixed later from the cleared HIS
    (0122).
- **Then:** fw builds the three values into the measurement build (never a release), and it is
  flashed by SWD into the running slot, never installed as an update (`preflight HOST
  --flash-before flash.txt` before, `--flash-after flash.txt` after the reset, as in step 3c).
  It keys nothing until it
  also holds E-PINS and P-TX-1: step 3c's build (one build if the cleared HIS is in by now).
  After step 5, remove DC power once it is flashed: a reset does not clear the latches
  (0127 item 4). Run
  phase 1 (`check HOST`) on it, then `preflight HOST --rf-path 3b/FILE` (the keyed protocols
  "can start", the bands left not keyable named), before phase 6. If the stored set holds a
  P-RF-2, the build uses that `t_settle` instead, with its own guard time (Annex P "Measurement
  build").
- **STOP:**
  - the provisional `t_rf_off` is not above 0 (`t_settle` of 97.75 ms or more): stop and report;
  - anything keyed, the bias above 0, or RF at the dummy loads during the checks;
  - a band whose bit is not confirmed: not a stop of the day, but that band stays not keyable.
    Leave it out of phase 6;
  - after step 5, any keyed step before DC power was removed.
- **Way back:** nothing is stored on the radio, but the latches keep step 5's last value until DC
  power is removed. The measurement build with the values is never a release; the day's release
  build goes back at the end of the session as before.

---

## Phase 6: keyed steps, under 0105

0105 (keyed measurements before calibration) is accepted (ON8ST, 2026-12-05). The keyed values of
Annex P are measured in a measurement build, under its flag. The phase needs:
- **Set-up:**
  - step 3c's measurement build (0105 item 1): the RF-path values of phase 5a (0123) and the
    HIS pin facts fw's key sequence needs (E-PINS and P-TX-1; step 1a feeds them, through the
    HIS); without both it keys nothing;
  - before the first key: P-SYS-1 shown or mitigated (0093) and ON8ST's go for keying (E-GO);
  - the bench conditions of 0105 item 6: a dummy load rated for the cap on the antenna port in
    use and one on the other, an external wattmeter in line, the operator at the bench for every
    keyed step, no antenna connected. A HackRF SDR behind a 60 dB, 50 ohm attenuator rated as
    that dummy load counts as one (0.2, 0.3);
  - the power cap of 0105 item 4: at most 5 W PEP at the first setting.
- **Order and rules:** spec analysis/measurement-protocols.md 0.1 (steps 4 to 10) and 0.2.
  - The order of the keyed steps:
    1. P-PWR-5 bias first, under 0112;
    2. P-SEN-3 leakage;
    3. P-PWR-1 and the P-SEN-1 power steps up to 5 W;
    4. the detector kind (2.4) and reverse power (2.5);
    5. the cap raised step by step;
    6. P-SEN-2;
    7. P-PWR-2.
  - The rules of 0.2:
    - at most 30 s keyed per step;
    - the PA temperature read between steps;
    - the supply never above 15.87 V. Only the protocol 5 under-voltage sweep goes below the
      range.
- **Command** (each keyed sweep, once its step is due):
  `g7250ctl measure pwr HOST --out STEP.csv --key --measurement --power-limit-mw MW
  --drive-cap N --secret-file F --meter --section S --freq HZ --drive N... [--load-ohm 25|100]`.
  - PTT is held only while a step lasts (`--key-ms`, at most 2 s). The drive starts at 25 or
    below and rises only after the wattmeter has been read.
  - Each keyed sweep also writes `STEP.words.csv` (every status packet with its time from the
    PTT edge). Keep it with the CSV. If protocol 3 later gives a detector response above 50 ms,
    rerun `sen1-file` or `pwr1-file` with `--settle-ms MS`; no new keying is needed.
  - The rows are the `--power` file of `measure sen1-file` (2.3 to 2.5) and the P-PWR-1 data
    (6.2). For P-PWR-1, run the 6.2 sweep twice per cap setting (6.2-b needs the repeat), then
    `g7250ctl measure pwr1-file HOST --meta meta.txt --sweep a.csv --sweep b.csv --out-dir .`.
- **Detector kind (2.4):** two runs at the same `--freq`, `--drive` and `--amplitude`:
  `--section 2.4-cw`, then `--section 2.4-two_tone --signal two-tone`. The wattmeter must show
  the same PEP for both. Each CSV goes to `measure sen1-file` as a `--power` of its own
  (repeatable).
- **P-SEN-3 (protocol 4):** keyed with all-zero DUC samples at full drive (the drive cap in force)
  for 10 s per band (`measure pwr --key --measurement --section 4.1 --amplitude 0 --drive N
  --key-ms 10000 --freq HZ`), with
  `g7250ctl measure sensors-log HOST --out p-sen-3.csv --label 4.1-0 --seconds 10` beside it
  (here band 0; `4.1-1` for band 1, and so on; at least 20 words). Then `--label 4.2` unkeyed,
  and `--label 4.3 --seconds 600` unkeyed for check 4-c. Every run after the first adds to the
  same file with `--append`; a label already in it is refused. Type the analyser's leakage per band (at the load) into
  leakage.csv and the scope's times per unkey into unkeys.csv. Data file, once P-SEN-1 and
  P-SEN-2 have theirs: `g7250ctl measure sen3-file HOST --meta meta.txt --log p-sen-3.csv
  --leakage leakage.csv --unkeys unkeys.csv --psen1 P-SEN-1.json --psen2 P-SEN-2.json --kind
  unit --out-dir .`. Its check 4-a stays open (the file does not pass) until P-RF-3 is in the
  build; then write it again with `--p-rf-off-mw` into another folder (`--out-dir p-rf-3`): the
  name is the run's start, and a data file is never overwritten.
- **P-SEN-2 (protocol 3):** the scope's rise times (3.2, 3.4) and the temperature time constant
  (3.3) go into the sensor file with fw's detection times and each sensor's plausible raw range
  (`raw_low`, `raw_high`, from HIS-11; 0137). Then `g7250ctl measure sen2-file HOST
  --meta meta.txt --log p-sen-2-3.1.csv --sensors p-sen-2-sensors.csv --out-dir .`, which
  prints the Table P-1 bytes (a board value).
- **DUC I&Q under PTT.** A newer reference model (tb/v1.1 8394acd and later), and the
  firmware, end a key that gets no DUC I&Q (the B10.5 underrun). `measure pwr --key` feeds the
  I&Q for the whole key. A key that ends early shows as unkey reason 3 and stops the sweep.
- **STOP:** any "STOP:" line (a fault, a limit tripped, the radio ended the key, the arm lost,
  SWR above 2 into 50 ohm). The band limit only skips the higher drives of that frequency.
- **The measurement flag** (0105 items 3 and 4):
  - `measure pwr --key --measurement` sets it itself, just before the session, with the power
    cap of `--power-limit-mw` and the drive cap of `--drive-cap`. It then keys each step under
    the measurement permit instead of record tx bit 4, which stays 0.
  - `g7250ctl measure flag HOST --secret-file F --cap-mw 5000 --drive-cap 25` sets it on its own
    (between sessions), and `--clear` clears it. A release answers 16, and a running session
    gets 57.
  - The power cap stays at most 5 W, and the drive cap at most 25 (10 % of full scale), unless
    `--raise` is given. Raise each only between sessions, after the external meter was read at
    the cap in force: for example drive caps 25, 64, 128, 255.
  - Every `--drive` of a sweep must be at or below the drive cap. A drive above the cap the
    radio puts in force is refused, and the flag is cleared again.
- **Way back** (0105 item 3): the measurement flag is cleared at every reset, session end and
  fault entry. Restore the calibration set with `g7250ctl calibration restore ADDR --secret-file
  F --from start-set.txt --backup FILE2`.

---

## End of the session

- Check every data file: `g7250ctl measure check DAYDIR/*.json`. Each must read "ok"; a
  deviation is fixed (or the file made again) before it goes out.
- Pack the day for spec: `g7250ctl report day DAYDIR` (the session folder). Check the summary:
  every data file and its verdict, and that only the secret file is left out. Send the archive
  and its SHA-256 as printed.

- Save `g7250ctl info ADDR`, `g7250ctl logs ADDR` and `g7250ctl calibration status ADDR`.
- Any test or candidate build that ran: replace it with a release build before the radio leaves
  the bench (0105 item 1; T-B6-28 test build). `g7250ctl install ADDR a.g7pk b.g7pk --secret-file
  F` for an update; check afterwards with `g7250ctl check HOST`.
