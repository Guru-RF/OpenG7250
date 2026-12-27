# Changelog of g7250ctl

The host tool's own record of what changed, toward r1.0, its first release. The owner's view is
spec's release notes (`analysis/release-notes-r1.0-draft.md` on `spec/draft`); this file follows
them and names the commits. Decisions are spec's `decisions/NNNN`; sections are those of
`spec/network-interface.md`; protocols are those of `analysis/measurement-protocols.md`.

## Unreleased: ctl/main toward r1.0

- **2026-12-26, licence to MIT (decision 0151):** g7250ctl is MIT, Copyright (c) 2026 Joeri Van
  Dooren (Guru-RF) and ON8ST, in place of GPL-3.0-or-later (0026 point 5): `Cargo.toml`'s
  licence and authors, the SPDX and copyright lines of every source and script, the MIT text in
  `LICENSE`, which `scripts/package.sh` now puts into the package, README, DEPENDENCIES.md (the
  protocol crate is MIT; the Unicode-3.0 note on `unicode-ident` stays) and
  `tests/dependencies.rs`. The entries below are left as they were written.
- **2026-12-27, 0153 (a) (spec a3714140):** B10.5's budget for `t_rf_off` + `t_settle` is
  97.75 ms (98.75 ms less `t_step` 1 ms). `measure rfpath` derives 0.7-3's `t_rf_off_us` as
  97 750 - `t_settle_us`, `measure check` holds a 0.7 file to it, and `measure prf3`'s check 4-d
  takes 97 750 (`rfpath::BOUND_US`); README, RUNBOOK and the tests follow (the 6710 us example:
  `t_rf_off_us` 91 040, P-RF-3 0100000000000163a0, as fw's `ctl_encodings` fixture).
- **Base:** spec 1.0 (tag `spec-v1.0`, 2026-11-21, decisions 0001-0066), with the decisions
  accepted after it: 0067-0083, and 0084-0115 (ON8ST, 2026-12-05; spec/draft bc0335a). The
  protocols are those of `analysis/measurement-protocols.md` at 6c0e125. The radio side it was
  checked against is fw/v2 up to d449c38 (its protocol crate is on ctl/main), and the emulator
  runs of backlog g (fw/v2 85a2c31) and PLAN 27 (fw-d449c38).
- **The decisions of 2026-12-05** are in force in ctl: section "Since the decisions of
  2026-12-05" lists what they brought, and "Waiting" what still depends on fw or the bench.
- **No key:** no command keys the radio outside the RUNBOOK's phase 6, and TX stays locked on
  every fw/v2 image (`NOT_CALIBRATED`; 0036).

### Management channel (A1.3-A1.10, Table A1-2)

- **Read commands:** `discover`, `info` and `stats` (550c210), then `logs`, `config get` and
  `calibration get` (f6c66f8).
  - The transport keeps the retransmission rules of A1.4 and 0069: the identical datagram, and
    at least 16 s for flash work (550c210).
  - `logs` reads pages and follows across a restart (f6c66f8).
  - The log ends on flag bit 1 (0074; 5f0f048).
- **Authenticated commands** (A1.10; b14233e):
  - one challenge per request, from the same socket;
  - a 33 is reported, never retried;
  - every write is read back, since replies are not authenticated;
  - the write session is ended with END_WRITE_SESSION.
- **Hints from statuses:**
  - 32 means no secret is set, and points to `set-secret` (0080; 957247d);
  - a 48 to a C-3 write names the lost state (0072; 37ed3c6), and a 48 with a region names
    the region (0039; 43ea58c);
  - a 33 after a stall names the restart (0081; cde9d0b);
  - a change to DHCP says the radio may move (0082; cde9d0b);
  - a status's text is looked up by its number, not by the Status enum (7a4f128).
- **A reply lost to a request that ends in a reset:**
  - It is resolved with IDENTIFY, never with UPDATE_ABORT (8ade0f8).
  - It counts as done only if the log names the request (c8f1471). Tag 11 tells for a factory
    reset (c8f1471), and a 32 to a retransmitted FACTORY_RESET is judged like a 33 (2a533a0).
  - Reset evidence is as A1.4 says it, and any restart ends the wait (bd0711f).
- **0074, the address change and the reset host:** an address change ends the write session; tags
  9 and 10 are "not known" while absent; abort with nothing to abort (5f0f048).
- **Update** (A1.8; 0043, 0067):
  - `install`, `status`, `abort`, `rollback` and package checks; status 64 (fae8466);
  - abort only a transfer in progress, and a changed running slot shows the reset (803cfc4);
  - a 55 on a block is a write failure, told apart from a restart (e0fee21);
  - "activated" only when the activation reply came (ca8bffb).
- **Return to stock** (A1.8a):
  - `return-to-stock`, `vendor-recovery` (reserved, 56) and `install-stock` (bb5fec9);
  - exit 5 when the switch is not confirmed, and `--resume` asks before the first erase
    (4d68735);
  - wording from the open-gate run (266bf29), and an abort before the first erase counts only
    when it answers 0 (092d134).
- **`--local-port`**, to send from a chosen local port through a firewall or an emulator
  (1421897).

### P2 host client (B2-B11)

- **The P2 client and the `p2` command:** session, set-up packets, the 100 ms keepalive, the arm,
  key edges and register writes (B5-B10; 07f750a).
  - The arm waits for the session, then for the TX_MODE_CLASS answer (ca8a875).
  - `Session::write_answered`; ATU_STATE and ANT_STATE in words (0124ef3).
- **`caps`:** the capability record dump (B4; 4fd0c31). Record fields at or beyond `cap_length`
  are absent, not asked (B4.8 rule 2; 643cb75).
- **Numbered High Priority packets** (B11.6a; 4e4dde0):
  - `--hp-unnumbered` to send without the numbering;
  - a PTT edge waits 30 ms past the arm and the last PTT (b4c0cce);
  - High Priority packets go at least 1 ms apart (B2.3 host note; 0054; c95577d).
- **Sequence numbers and words:**
  - General, DDC-specific and DUC-specific packets carry sequence number 0 (B2.7; c5036ad);
  - a DUC0 word at a TX range edge stays inside the range (B3.8; 9745027);
  - unfilled High Priority status fields show as such (B4.8 `status_fill`; 3c4b4f9).
- **`p2 rate`:** the read-only DDC0 receive check (T-B6-08; 8cef929). A rate STOP names the
  host's load (c497da7).
- **Against fw/v2, from fw's cross-check and re-review:**
  - No session over another host's (935a1f7).
  - A takeover is seen by fw/v2's notice (TX_ARM_STATE alone, drop reason 4) and confirmed by
    IDENTIFY tag 14 (36f7a04). The answer to the session's own TX_ARM is not a notice
    (0466df8).
  - A due keepalive goes out after a bounded drain of what is waiting (3189e65, fabcbb3).
    IDENTIFY goes on a socket of its own (fabcbb3).
  - `Session::start` clears the last session's registers (ddd5bac).
  - Telemetry is read by the record's `tlm_desc`, and a cell without its SENSOR_VALID bits is
    empty (B4.8, B9.5; 75993da). A tlm_count of 0 means SENSOR_VALID only (b79db24), and
    TLM_SWR 0 is not valid (d11bf21).
  - `p2 regs` shows what the radio does not have as absent (UNKNOWN_ADDRESS, `cap_length`;
    45396c2).
  - Calibration writes near a session's stop try a 57 again (70a6be4).

### Network path (B11.15)

- **`net-check ADDR`** (read only) says whether this host is in the radio's own subnet, and so can
  open a P2 session, or outside it (dd65207). The radio enforces that since fw/v2 2626c4f.
  - Outside, behind a router, it has discovery and identification only, and needs a bridged
    link.
  - It names the interface this host would use, and says whether the radio is link-local.
  - A link-local radio takes any source on its link (0111; 4c91fe3).

### Measurement tools (Annex P; the measurement protocols)

- **`measure sen`:** the P-SEN logger (0971947).
- **`measure supply` and `measure sen1-file`:** the P-SEN-1 data file (protocol 2; dfbf148).
  The exciter is not fitted (protocols O7; eb65acd). `--settle-ms` (61f05d8).
- **`measure rx`:** the T-B6-28 confirmation of a P-RX-2 candidate.
  - It started with e0c700f; the rate index comes from the rate (2631d20).
  - Forward power is logged while the frame is written (protocol 1.2-a; 8a01fb0).
  - It uses fw/v2's candidate route. The store is written only with `--keep`, after a pass
    (8dd5099).
  - A taken candidate is told by the stored id, read back (23be5e0).
- **`measure rx1-file`:** the P-RX-2 data file (protocol 1.3; 2509265).
- **`measure rxlevel`:** DDC0 data at known input levels (P-RX-2, P-SEN-5; 665d52a). An all-zero
  capture gives empty cells (4277956).
- **`measure pwr`:** the P-PWR-2 sweep.
  - A dry run and a gated key (86c9391).
  - A meter reading per step, with the band limit and fault stops (c962fa8).
  - The PA thermometer between keyed steps, with a stop above 60 °C (d3013d0).
  - A two-tone source (protocol 2.4; 172fce8), and each key's words kept (61f05d8).
  - It arms only with its session limits in force as asked; `--power-limit-mw` is at most
    100 000 (bb42818).
  - `--drive-cap`: no drive above the cap in force (spec a321d95; 0cbd3db).
- **`measure pwr1-file`:** the P-PWR-1 data file (protocol 6.2; 628b3c0).
- **`measure check`:** data files against the protocols' form (protocol 0.5; 37fb947).
- **Calibration set commands:** the TX calibration procedure and `calibration status`, `save`,
  `add` and `restore` (Table M-5; 0541aaf). They say that a P-SEN-1 or P-PWR-1 entry has no
  effect on fw/v2 yet (35dd73a).

### The first radio session

- **`check HOST`:** the read-only first power-up check, pass, note or STOP per step (92e1b1f).
  A STOP on the status count gives the session's timeline, as the live session case prints it
  (PLAN 27; this commit).
- **`preflight HOST`:** what the radio says, and which protocols can start and why not
  (67c30c5). It names the closed FPGA bus gate (ebd32d2).
- **`report HOST`:** a read-only bundle for fault reports (dc0c819, 0205504). `report day` packs
  a radio day's folder as one archive for spec (a0c1d1e).
- **`capture`:** scope CSV exports into the testbench's readings file (62c65a5). A bus gives an
  event only when its value changes (8cd8438). tb's T-A3-27 dry run passed with it.
- **RUNBOOK.md:**
  - the first radio session, one page per phase (9f73f6c);
  - the radio day end to end (protocols 0.1, 0.2; 0161088);
  - one sequence with the testbench, and the drive cap (89757eb);
  - after spec's cross-check, with CALIBRATION.md (ca6ec21);
  - step 3b and phase 5a: spec's step 0, the unkeyed RF-path checks of protocol 0.7 (0123), gate
    every keyed step, and the measurement build keys only once their values are built in.
- **Command examples:** every command the RUNBOOK uses shows its example in `--help`, and the
  pages' command lines parse (9e013da).

### Security

- **The secret** comes from `--secret-file` or `G7250_SECRET`, never the command line. It is
  never printed. A generated one is written to a new 0600 file before it is sent (b14233e).
- **Keep the old secret file until the radio has restarted once since a change:** the store may
  fall back to the older generation at a start (0069 addendum; 63e6a1f).
- **Windows:** a generated secret file there gets a warning (bd0711f).
- **SECURITY.md** (e15e480):
  - a warning for a secret file others can read;
  - a test that no output path prints any part of a secret.

### Build and packaging

- `--version` names the commit it was built from (3126c35).
- DEPENDENCIES.md has the licence of every locked crate, kept in step by a test (4a0a05c).
- `scripts/package.sh` makes a reproducible release package for one checkout path (6ebad42,
  6596e5f). `scripts/mkimg.py` makes a synthetic image for the trial-boot path (8c1b582).
- `scripts/check.sh` runs:
  - the tests, both without and with `live-tests`;
  - `cargo doc` with `-D warnings` (f4ef5bd);
  - clippy for the five release targets (adca69d).
- `scripts/p2-relay.py` and `p2-capture-check.py` are for watching another P2 host (d3cb1c1).

### Tests

- **Live tests:** `tests/live.rs`, the P2 client against the reference model or the emulator
  (835924d, 346b869, dc51cf3, 9508f63).
- **Fuzz:** fixed-seed fuzzing of every decoder of radio input (00ce9f5). It now also covers:
  - a watchdog per case, so a hang fails;
  - a running session fed random datagrams;
  - the DDC0 analysis (1767531, 305e4f5).
- **Radio-day rehearsal:** against a fake bench. It found the 13 % power error and the section
  ids written as numbers (d97643c).
- **Flaky tests:** two fixed at their cause (f4476a4).

### Documents

- **OPERATOR.md:** the one-page operator guide (1e5136f, 55f5d53).
- **The other pages:** CALIBRATION.md (0541aaf), RUNBOOK.md (above), SECURITY.md (e15e480).
- **README.md:** the reference for every command.

## Since the decisions of 2026-12-05

ON8ST accepted 0084-0115 as the answer sheet recommended. In ctl:

- **0105, the measurement build:** `measure flag` sends `SET_MEASUREMENT_FLAG` (0x0070) in its
  5-byte form, a power cap and a drive cap. `measure pwr --key --measurement` sets the flag just
  before its session and keys under it. The 0105 item 4 guards apply before anything is sent
  (e0708c1).
- **0098, `GET_SENSORS_RAW`:** `sensors raw` (3318fac), and `measure sensors-log`, the logger of
  protocols 3 and 4. Data files built from it carry `"source": "get_sensors_raw"` (8d4928e).
- **P-SEN-2, protocol 3:** `measure sen2-file` (f2564b9). The read period is the largest age of
  the word, reply uptime less read time (spec 6c0e125), and detection times come from fw
  (c7d7100; dcc3de6). A board value (0094 (b)): its Table P-1 bytes are printed, and nothing is
  written to the radio.
- **P-SEN-3, protocol 4:** `measure sen3-file` (ea0b3a5). The threshold is the larger of 4 x the
  leakage and the noise. Check 4-a stays open, so the file does not pass, until P-RF-3 is in the
  build. The CW gap is stated, not judged (e9cf198).
- **6.1, the PA bias key:** `measure pwr --key --section 6.1` keys all-zero DUC samples
  (`--amplitude 0` exactly) at the drive cap in force, 2 s per key. No power file takes its rows
  (openg7250's (a), spec ee10ae5a; this commit).
- **5-sen1 at the 50 MHz step:** `measure pwr --section 5` at 50 MHz needs `--psen1 FILE`, the
  passing P-SEN-1 file. With one set per band, each step's forward reading, converted with its
  50 MHz set, is held to the wattmeter within 5 %, else the sweep stops. A stored P-SEN-1 must be
  that file's (spec 98b5fb00, 6670be7e; this commit).
- **P-PWR-1 and a 0 W `tx_band` entry:** with one set per band, the 0 W entry's set is the
  highest measured band's, marked `copied_from`, so there are tx_band_count sets and 6.2-e
  holds; `measure check` checks the copy (spec 6670be7e, O5; this commit).
- **P-SEN-3's 4-bands and a 0 W `tx_band` entry:** the 0 W entry is named, not missing (spec
  98b5fb00; this commit).
- **P-SEN-1 and a 0 W `tx_band` entry:** 2.3-d counts the entries with a maximum above 0 W and
  names a 0 W one (50 MHz until P-PWR-2) instead of missing it. With one set per band, the 0 W
  entry's set is the highest measured band's, marked `copied_from`, so there are tx_band_count
  sets; `measure check` checks the copy (spec 98b5fb00, O5; this commit).
- **`measure check` and a failed file:** the value's table rules apply to a passing file only;
  a fail or open file is judged on its form (0.5, spec 98b5fb00). Its failed P-SEN-1 and P-SEN-2
  files had deviated on placeholders in the second rehearsal (this commit).
- **P-SEN-1's 2.4-a names a zero forward word:** 2.4 rows whose CW forward word averages 0 said
  "no 2.4 readings"; the check now says the word is 0, and names a missing section by its
  `--section` (the second rehearsal, where the model's sensor words stay 0; this commit).
- **`sensors-log` on one socket:** a step 1 run (`--label 4.1-B`) read the stored set's bias
  codes on a second socket, which `--local-port` refused (exit 4). It now reads them on the
  polling client before it polls (the second rehearsal; this commit).
- **4.1, protocol 4 step 1's key:** `measure pwr --key --section 4.1` keys all-zero DUC samples
  at the drive cap in force, up to 10 s per key (`--key-ms 10000`), the only section above 2 s.
  The session's `MAX_ZERO_IQ_KEY` (10 s) applies to amplitude 0 only (openg7250's (a); this
  commit).
- **The unkey of a keyed step:** PA enable is cleared 150 ms after the PTT release, longer than
  t_rf_off's bound (98.75 ms), with the session kept going meanwhile. Cleared straight after the
  release, it reached tb's model (ce76020) while the radio still counted as keyed, and every key
  read as ended by the radio (unkey reason 7, B10.10). The key's words are timed from the real
  PTT edge, and the words after the release stay out of the rows and the words file (the second
  rehearsal, this commit).
- **0123 and 0125, protocol 0.7:** `measure rfpath` (c7e48e4).
  - `--step filter` and `--step settle` run checks 1 and 2 with `RF_PATH_TEST` (0x0071), renewed
    within the 2 s while the operator answers, and always end with frame 0, T/R 0.
  - `--step record` writes the P-RF-path data file to spec's fields (b00262a7). On a pass,
    P-RF-2 and P-RF-3 are its `encoded` object for fw's measurement build.
  - `--dry-run` sends and writes nothing, and `measure check` knows the form.
  - `preflight` lists 0.7 after 2.2, and every keyed protocol "waits on step 3b" until
    `--rf-path FILE` names 3b's passing file, once fw's build with its values runs; it then names
    the bands step 3b left not keyable (62f248f).
  - 0127 (spec 47d9333e, c54361ab): `--step atu` (step 5, the ATU latches with the 5-byte
    `RF_PATH_TEST`; one bit changed per command; the power-off rule said before and after) and
    `--step send` (step 6, SEND at receive and transmit). Their `0.7-4` and `0.7-5` rows go into
    the file as readings only. A relay that did not click is now `""` (b0062e2).
  - `preflight` reads the log for the power-off rule of 0127: a keyed protocol waits while a
    "rf-path test latches" entry follows the last "start after power-on" (spec c54361ab,
    f9a9650a), and, once step 5 is known, until `--dc-removed` (d848157).
  - Each live step ends with `END_WRITE_SESSION` after its closing frame 0, T/R 0. Without it
    the next step, from another port, got status 35 for 60 s (A1.10; the second rehearsal on
    tb's model, this commit).
  - Step 5's reference command gives the first `0.7-4` row, with latch `all` and bit null: the
    relays that changed at it, the power-on state (spec 311fc288; 02cd478).
  - The dry run of the whole sequence against tb's refmodel measurement build (tb/v1.1 4ae045c,
    2026-12-06) found that check 2 timed, and `0.7-2` required, a "change" between adjacent
    bands on one filter bit, where no relay moves. Both now skip such pairs. `preflight` names
    all five steps (0a42528).
  - The SWD flash of a measurement build (checklist 4.5 (a1), spec 72d7ef6, 612091ef):
    `preflight --flash-before FILE` checks the running slot (IDENTIFY tag 23), no trial pending
    (tag 10) and no staging open (`UPDATE_STATUS` idle), names the slot's sectors (tag 25) and
    writes the radio and slot to FILE; `--flash-after FILE` checks the same radio and slot, no
    trial, and fw's "measurement build:" start lines in the log since the last start (fw/v2-m1
    0bb3282; no version string ends in `-measure`). Exit 1 if a check fails (21552fc).
  - `preflight --rf-path` no longer takes the 3b file as the operator's word: the keyed protocols
    wait until fw's start lines since the last start show the file's `encoded` P-RF-2 and P-RF-3
    and its `chain_a_bit`, and a difference is named (fw/v2-m1 0bb3282; 59bdbd1).
  - From fw-m2's review: update state 2 (rolled back, until the next `UPDATE_ACTIVATE`) no longer
    blocks the flash check or any protocol; 1 and 3 do (spec aa493bcf). A log with no start entry
    is named as possibly wrapped; a stored P-RF-2's `t_settle` is named as in force (1db8e40).
  - The data files' `build` gains `start_lines`: fw's "measurement build:" lines from READ_LOG
    since the last start, none for a release (spec bb2b5d7a). `version_string` stays IDENTIFY's
    MAJOR.MINOR.BUILD, with no suffix. `measure check` takes the field as optional (0bd41e3).
  - `--flash-after` also needs discovery byte 23 non-zero: with the start lines, the proof of a
    measurement build (0105 addendum, ON8ST 2026-12-07; spec 9742786a; this commit).
- **Protocol 4 step 5, the RF-gone decay (0116):** `measure rf3-file` writes P-RF-3 in mode 0
  as its own board data file from the scope's unkey times (spec a4bceb42, 5f440ce2): `t_rf_off`
  is the longest decay + 10 %, and check 4-d tests it plus the `t_settle` in force against
  98 750 µs. There is no `source`; the 9 bytes are printed for the spec change, and `measure
  check` knows the form (c9751fc).
- **P-PWR-2, protocol 5:** `measure pwr2-file` (spec a4bceb42, e80c863a). It takes the measured
  and chosen rows (`rating_source`), derives Table P-3's fields, and runs checks 5-a, 5-b (open
  with no run 2), 5-c, 5-swr, 5-temp (open until P-SEN-6) and 5-chosen. On a pass it prints the
  60 bytes for the spec change. `measure pwr --key` takes `--section 5`, with a two-tone allowed,
  and `preflight` names the command (bcdf860). The 50 MHz step (0128 (a), ON8ST 2026-12-06):
  under `--measurement` in `--section 5`, `measure pwr` keys the record's 0 W 50 MHz entry at
  the flag's cap, only with `--rf-path`, a passing P-RF-path file that confirms its filter bit
  (this commit). `measure rf3-file` names P_rf_off as ON8ST's choice (O5, 59e8150).
- **P-PWR-5, protocol 6.1:** `measure pwr5-file` (spec a4bceb42, 5f440ce2): the codes per
  channel from the typed bench rows, checks 6.1-a to 6.1-c, and on a pass `encoded` and the
  `calibration add` line. `measure sensors-log` adds `bias_ch2`, `bias_ch7` and `bias_ch8` to
  protocol 4 step 1 rows, from the stored P-PWR-5, for 6.1-b. `measure check` knows the form; a
  file with no raw word has no `source`. `keyed` and `chosen` are JSON booleans (2a8d58c).
- **0111:** `net-check` takes a link-local radio as reachable from any source on its link
  (4c91fe3).
- **0095, 0106, O6, 0094 (b), 0112:** the encodings are in Table P-1. The texts of preflight,
  the data files, CALIBRATION.md, the RUNBOOK and the README are now those of the accepted
  decisions, and the protocols commit is 6c0e125 (this commit).
- **Tests:** p2_burst judges its 2 ms window on the kernel's arrival stamps (241b370).
- **The radio day rehearsed on the reference model** (PLAN 26; tb/v1.1 6942b1f, measurement
  build, no set, TX locked):
  - `measure pwr --key --dry-run` rehearses each keyed line as it will run, nothing keyed and
    no flag set;
  - `measure sensors-log --append` keeps protocol 4's steps in one file;
  - the data-file commands make their `--out-dir`, and a run written again goes into another
    folder (the name is the run's start, 0.5);
  - `net-check` and `measure rx` work with `--local-port` (one socket at a time; PLAN 27 found
    the second);
  - the RUNBOOK follows all of these (this commit).
- **fw checks the accepted encodings:** fw/v2 d449c38, on ctl/main by the PLAN 17 merge, checks
  the Table P-1 encodings when a set is written. `calibration add` and the data-file commands
  now note only an entry it does not check (this commit).
- **The protocol crate's commands:** product/firmware comes from fw/v2 d449c38 by merge (0037).
  `sensors raw`, the logger and `measure flag` now send `Command::GetSensorsRaw` and
  `Command::SetMeasurementFlag`, and decode with the crate's `SensorRaw` and
  `decode_sensors_raw`, no longer by code (this commit).

## Waiting

- **P-RF-3 in the build:** until then P-SEN-3's check 4-a stays open, and its file is written
  again once `P_rf_off` is set.
- **Protocol 5 (P-PWR-2):** no data-file command of its own in ctl yet.

## Not run yet

- **The Linux interface listing of `net-check`** (`getifaddrs`) is compiled by clippy, but has
  not run: og7250's rgate hosts have no Linux lane. macOS ran it.
- **The live suite on an emulator instance with fw/v2** (backlog g) ran on 2026-12-02 (fw/v2
  85a2c31, rgate job mx65e25p-m5cmini-62173). 11 tests ran and passed. The one that needs a
  secret (`measure_rx_leaves_the_stored_set_unchanged`) skipped; it runs on the next fresh
  instance, with a secret set at the job's start.
