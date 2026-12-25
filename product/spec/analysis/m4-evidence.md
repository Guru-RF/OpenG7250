# M4 evidence (status report)

> **Update 2026-12-05:** ON8ST accepted every proposed decision 0084–0115 as the answer sheet
> recommends (spec/draft bc0335a; (a) throughout, except 0094 (b), 0113 (c), 0114 (b), 0115 (a)),
> and the 14 emulator tests are numbered (T-A3-E01..E09 → T-A3-69..77, T-B10-E01..E05 →
> T-B10-49..53). Where this file calls those decisions or tests "proposed", they are now accepted
> and in force; the proposed Annex P encodings are in Table P-1.

- Status: analysis, 2026-12-01, with the 70476ff results; the counted emulator run 85a2c31 added
  2026-12-02 (section 6, per test); the runs after it, the dedd9601 count and the rerun added
  2026-12-25 (section 8; the count's per-row results and the rerun's figures pending); the reference-model recount at tb/v1.1 57629d6d
  added 2026-12-25 (sections 2, 3, 6, 8). Changes
  nothing normative. No decision yet names what closes
  M4; this file lists the transmit tests the way `analysis/m3-evidence.md` lists M3's, so that
  such a list can be drawn up from it. Test outcomes only; no RE content.
- Inputs:
  - the T-B10 tests of `spec/network-interface.md` at spec/draft 6c020c1, with the extra
    tests T-B10-L01, -L07, -L09, -L11 and -L13;
  - the catalogue in the tb tree (`testbench/catalogue/catalogue.json`, built from `spec/draft`
    2fc2667): scope, target, pending Annex P values and needed fixtures;
  - tb's test bodies at tb/v1.1 28980de (the `@test` registrations in `testbench/testbench/`;
    "whole" marks a test that has no pass while one of its parts stands);
  - tb's gap list `testbench/docs/model-coverage.md` (tb/v1.1 28980de; run at tb/v1.1 70476ff):
    the parts each test has on the reference model, by the gap behind them (tb's group numbers);
  - tb's per-test results of the reference-model runs at tb/v1.1 70476ff (model 52eb4aa; TX
    unlocked and locked, fresh; 1 Dec 2026, sent by tb directly), for every B10 test;
  - tb's reference-model recount (tb/v1.1 57629d6d against 70476ff; rgate my362csg, a plain job, and the quiet rerun my3ayoyf for the timing rows; 25 Dec 2026, relayed by the openg7250 session): three variants, unlocked (`--tx unlocked`), locked (`--tx locked`) and settle (`--tx unlocked --relays settle --t-rf-off-ms 10`, no 70476ff baseline); per row in tb's rows file, kept at `.work/model-recount-57629d6d-rows.tsv` at the repository root (local, not tracked). The rows carry the runner's status only (pass, fail, skip, blocked): a part shows as skip, so a 57629d6d skip of a test that was a part at 70476ff is written "part" as at 70476ff; tb's gap list is not redone at 57629d6d (its content is as at 28980de). Totals: unlocked 309 pass, 1 fail, 121 skip, 1 blocked; locked 195, 0, 112, 125; settle 310, 3, 118, 1; the four fails are timing rows (T-B9-01 unlocked and settle, T-A3-02 and T-B10-40 settle) that pass in the quiet rerun, so 0 fails in all three variants; 432 rows against 300 (132 new, none removed, 19 changed): section 3 counts it.
- Words as in `analysis/m3-evidence.md`: **pass**, **part**, **skip**, **no body**.

## 1. What M4 is

Design note §6, M4 row: "TX via arm and P2 transmit bit, TX IQ, drive level, within all limits;
AetherSDR G7250 backend transmits" (0007, 0012, 0015; HIS-03, -10, -12, -17). B10: transmit only
after M3 is closed (0007, header; 0092, proposed, says how M3 closes).

Gates before the first key on the radio, whatever list closes M4:
- `tx` bit 4: the calibration set holds every value of the Annex P freeze rule (A1.12; 0035);
- 0093 (proposed): P-SYS-1 shown, or a mitigation decided by ON8ST;
- M3 closed (B10 first paragraph).

The AetherSDR half of the M4 row is outside the bench and not covered here.

## 2. Summary

| Set | Count |
|---|---|
| T-B10 tests in the spec, with the five L tests | 52 |
| Out of v1.0's scope (T-B10-15, -37; 0030: KEY and hardware CW not in v1.0) | 2 |
| In v1.0 | 50: catalogue target needs-radio 31, emulator 19 |
| With a bench body at tb 28980de | 50 of 50 (15 of them "whole") |
| With a part on the reference model (tb's gap list) | 13 |
| On the reference model (70476ff) | 39 pass, 10 part, 1 skip (T-B10-01, not applicable) |
| On the reference model (57629d6d, the recount) | the same: 39 pass, 10 part (skip in the rows), 1 skip |
| In the counted emulator run 85a2c31 (2 Dec), B10 | 10 pass, 2 skip, 7 blocked (section 6) |
| In the dedd9601 count (2026-12-24 to 25), B10 | section 8: per row; the rerun pending |

Every v1.0 T-B10 test has a body. Each part is a gap of section 4; no T-B10 test fails where it
counts.

## 3. The 50 v1.0 tests

Updated 2026-12-25: the reference-model column is tb's recount at tb/v1.1 57629d6d (inputs; jobs
my362csg and my3ayoyf), with 70476ff where it differs. Every result that counts is as at 70476ff;
the TX-locked tests on the unlocked model and T-B10-40 on the settle variant are named in their
cells. The emulator column is the dedd9601 count (section 8), "not in the
count" for a needs-radio test. The rerun on 6185106c or later replaces it.

"Reference model" is the result at 57629d6d that counts: the unlocked instance, the locked one
for a TX-locked test (T-B10-41, -42, -L01, -L07, -L11), both for T-B10-10. "Part on the model" is
tb's group and part, "none" where tb's list names no part. The last column is what the radio
run needs beyond the gates of section 1, from the catalogue.

| Test | Subject (spec, shortened) | Target | Body (28980de) | Reference model | Emulator, dedd9601 count (section 8) | Part on the model (tb group) | On the radio later: needs |
|---|---|---|---|---|---|---|---|
| T-B10-01 | With `tx` bit 1 = 0, no arm is accepted and nothing keys. | emulator | yes | skip (not applicable: the claim is about a build without TX; r1.0 reports `tx` bit 1 = 1, 0036) | skip (repro) | 11: its second case on `--tx locked` | — |
| T-B10-02 | An arm with the correct `token XOR ARM_MAGIC` is confirmed by … | needs-radio | yes | pass | not in the count | none | — |
| T-B10-03 | Each arm precondition of B10.2 item 3, when violated, rejects the arm … | emulator | yes | pass | pass | none | — |
| T-B10-04 | A PTT bit already 1 at confirmation does not key; a later 0→1 edge … | needs-radio | yes (whole) | part | blocked (repro) | 12: a PTT packet that crosses the arm confirmation (the model handles its sockets in order) | — |
| T-B10-05 | A stale token from an earlier arm or session does not arm. | needs-radio | yes | pass | not in the count | none | — |
| T-B10-06 | An arm without `TX_MODE_CLASS` is rejected with `NO_MODE_CLASS`; with … | needs-radio | yes (whole) | part | not in the count | 4: the AM carrier and PEP settling "within 200 ms" | values P-PWR-3 |
| T-B10-07 | While keyed, no High Priority packet for 500 ms (or the written … | needs-radio | yes | pass | not in the count | none | — |
| T-B10-08 | `KEYED_TIMEOUT` values above 500 ms or below 100 ms are not accepted. | emulator | yes | pass | pass | none | — |
| T-B10-09 | Continuous TX for 5 min (or the stricter value) unkeys and keeps the … | needs-radio | yes | pass | not in the count | none | fixtures time.scale |
| T-B10-10 | A DUC rate other than 192 or bits other than 24 refuses TX IQ and … | needs-radio | yes (whole) | pass (both instances, each judging the half the other cannot) | not in the count | 11: the 14-before-3 half on `--tx locked`, the 3, 4 and EER half on `--tx unlocked` | — |
| T-B10-11 | With TX source PTT and CW select clear (DUC-specific byte 5 bit [1] = … | needs-radio | yes | pass | not in the count | none | values P-TIM-2 |
| T-B10-12 | A TX request with DUC0 outside the transmit ranges does not key. | needs-radio | yes | pass (at 57629d6d from a duplicate body under the same id; tb/v1.1 d48c2be5 removed it, and its model rerun my3cok5y passes the one body unlocked and on settle, blocked locked) | not in the count | none | — |
| T-B10-13 | SEND is asserted only while armed and keyed, before RF, and released … | needs-radio | yes (whole) | part | fail (ek) | 9: `hw.trace` pa_dac (0088, proposed); 14: SEND released at a fault entry, judged with the faults of A3.5 | fixtures hw.observe |
| T-B10-14 | `ATU_TUNE` without arm does not tune; with arm it tunes within its … | needs-radio | yes (whole) | pass | not in the count | none | — |
| T-B10-16 | A `KEYED_TIMEOUT` write outside 100–500 is rejected with `BAD_VALUE`; … | emulator | yes (whole) | pass | pass | 11: on a locked model | — |
| T-B10-17 | DUC-specific byte 5 bit [0] (EER) set refuses TX IQ with reason 12. | needs-radio | yes | pass | not in the count | none | — |
| T-B10-18 | DUC-specific bytes 14–15 = 0 and byte 16 = 0 are read as 192 ksps and … | emulator | yes | pass | blocked (repro) | none | — |
| T-B10-19 | `TX_MODE_CLASS` values 0 and above 4 are rejected; the class returns … | emulator | yes | pass | pass | none | — |
| T-B10-20 | A repeated correct arm write while armed is answered and does not … | needs-radio | yes | pass | not in the count | none | — |
| T-B10-21 | DUC I&Q from a source other than the owner's IP address and port … | needs-radio | yes (whole) | part | not in the count | 8: DUC I&Q from another IP address (another port is judged) | — |
| T-B10-22 | `ATU_TUNE` = 1 while not armed is rejected with `NOT_ARMED` and does … | needs-radio | yes | pass | not in the count | none | — |
| T-B10-23 | During ATU tuning a PTT edge neither keys nor ends the tune; no High … | needs-radio | yes | pass | not in the count | none | — |
| T-B10-24 | With TX source PTT, CW select clear and `TX_MODE_CLASS` = 2 (CW), a … | needs-radio | yes (whole) | part | not in the count | 1: source KEY, no underrun check | values P-TIM-2 |
| T-B10-25 | General byte 58 bit [0] cleared while keyed unkeys with `TX_STATE` … | needs-radio | yes | pass | not in the count | none | — |
| T-B10-26 | With byte 5 bit [0] set, a dash bit held at 1 for 720 ms is not cut; … | needs-radio | yes (whole) | pass | not in the count | none | — |
| T-B10-27 | A `TX_MODE_CLASS` write with another value while keyed unkeys first … | needs-radio | yes | pass | not in the count | none | — |
| T-B10-28 | `ATU_TUNE` = 1 while a tune cycle runs is a no-op and the cycle … | needs-radio | yes | pass | not in the count | none | — |
| T-B10-29 | With byte 5 bit [0] clear, bits [1] and [2] never key; with bit [0] … | needs-radio | yes | pass | not in the count | none | — |
| T-B10-30 | After a tune cycle that fails, is aborted or ends by a takeover, the … | needs-radio | yes (whole) | part | not in the count | 8: a tune cycle ended by a takeover | — |
| T-B10-31 | `ATU_TUNE` = 1 repeated 100 ms after a cycle ended is a no-op … | needs-radio | yes | pass | not in the count | none | — |
| T-B10-32 | With TX source PTT, CW select clear and no DUC I&Q at the key, the … | needs-radio | yes (whole) | part | not in the count | 4: the DUC gets zero samples while the FIFO is empty | values P-RF-3, P-RF-2, P-TIM-2 |
| T-B10-33 | With CWX selected and keyer speed 20 wpm: with iambic set, both bits … | emulator | yes | pass | pass | none | values the full calibration set; fixtures key.log |
| T-B10-34 | Break-in clear, CW selected, armed: a PTT 0→1 edge keys (T/R relay, … | needs-radio | yes (whole) | part | not in the count | 1: KEY closures forming RF, a closure held at the PTT edge; 4: the element's trailing ramp at the PTT release | fixtures hw.observe |
| T-B10-35 | Break-in clear, armed, no PTT: KEY closures and CWX paddle edges form … | needs-radio | yes (whole) | part | not in the count | 1: KEY closures and their report in status byte 4 | — |
| T-B10-36 | Break-in set, armed: inside a PTT transmission a KEY closure or CWX … | needs-radio | yes (whole) | part | not in the count | 1: a KEY closure inside a PTT transmission; 14: the byte 5 change judged while still keyed | — |
| T-B10-38 | With TX source PTT and CW select clear, a DUC-specific packet with … | needs-radio | yes (whole) | pass | not in the count | none | — |
| T-B10-39 | With break-in clear, CW selected and `t_settle` 20 ms (reference … | needs-radio | yes | pass | blocked (repro) | none | values P-RF-2 |
| T-B10-40 | With break-in clear, CW selected and no element, a PTT bit held by … | needs-radio | yes | pass; settle variant: fail under load, pass in the quiet rerun my3ayoyf | blocked (repro) | none | — |
| T-B10-41 | With record `tx` bit 1 = 1 and bit 4 = 0 (transmit parameters of … | emulator | yes | pass (locked; unlocked: skip at 57629d6d, fail by design at 70476ff) | pass | none | — |
| T-B10-42 | With record `tx` bit 4 = 0, DUC I&Q from the owner is discarded and … | emulator | yes | pass (locked; unlocked: skip at 57629d6d, fail by design at 70476ff) | pass | none | fixtures hw.observe |
| T-B10-43 | With CWX, iambic set, *S* = 20 wpm and *W* = 50: a held dot paddle … | emulator | yes | pass | pass | none | values the full calibration set; fixtures key.log |
| T-B10-44 | Weight: at *S* = 20 wpm, *W* = 66 gives dot marks of 79.2 ms with … | emulator | yes | pass | fail (ek) | none | values the full calibration set; fixtures key.log |
| T-B10-45 | Strict character spacing: with bit [6] set, a paddle pressed 1.5 *T* … | emulator | yes | pass | pass | none | values the full calibration set; fixtures key.log |
| T-B10-46 | Iambic, dash paddle held: (a) dot paddle also pressed during the dash … | emulator | yes | pass | pass | none | values the full calibration set; fixtures key.log |
| T-B10-47 | An ATU tune cycle (reference model with a complete calibration set) … | emulator | yes | pass | blocked (repro) | none | values the full calibration set |
| T-B10-L01 | TX frozen: record `tx` reads bit 0 = 1, bit 1 = 1 (0036), bits 2 and … | emulator | yes | pass (locked; unlocked: skip at 57629d6d, fail by design at 70476ff) | pass | none | — |
| T-B10-L07 | TX frozen: `ATU_TUNE` = 0 from the owner is accepted as a no-op, … | emulator | yes | pass (locked; unlocked: pass at 57629d6d, fail by design at 70476ff) | pass | none | — |
| T-B10-L09 | TX frozen: `TX_MODE_CLASS`, `KEYED_TIMEOUT`, `LIMIT_TX_TIME` and … | emulator | yes | pass | pass | none | fixtures hw.observe |
| T-B10-L11 | TX frozen: the HIS 85 safe state is held, traced from power-on, … | emulator | yes | pass (locked; unlocked: skip at 57629d6d, fail by design at 70476ff) | pass | none | fixtures hw.observe, power.cycle, net.hosts |
| T-B10-L13 | TX frozen: `TX_STATE` bit 4 (PA disabled by the host) reads 1 while … | emulator | yes | pass | pass | none | — |

The rows numbered since 70476ff, T-B10-48 to -58, on the model at 57629d6d (unlocked, settle the
same for each; locked after the semicolon): pass T-B10-48 and -55 (locked blocked), -49 to -54
(locked skip), -56 (locked pass); T-B10-57 skip (locked pass); T-B10-58 skip in all three (a timing
row).

## 4. What is missing to show it, by gap

| Gap (tb group) | Tests and their part | Shown by |
|---|---|---|
| 1 The KEY input | T-B10-24, -34, -35, -36: KEY's half of each rule; the KEY pin is not in v1.0 (0030), the bodies run the CWX half | not needed for v1.0; on the emulator or the radio if KEY comes in |
| 4 The PA's time course | T-B10-06 (AM carrier and PEP settling within 200 ms), T-B10-32 (zero samples while the FIFO is empty), T-B10-34 (the trailing ramp at the PTT release) | a model PA with a time course and sample values, the emulator, or the radio after Annex P; none of the three is in the dedd9601 count, so the radio |
| 8 A second bench host | T-B10-21 (DUC I&Q from another IP address), T-B10-30 (a tune cycle ended by a takeover) | a bench with a second host or address (`net.hosts`); neither is in the dedd9601 count |
| 9 Emulator-only fixtures | T-B10-13 (`hw.trace` pa_dac, 0088 proposed) | the emulator: in the dedd9601 count on the keying build, fail (SEND asserted at the key before RF at disarm; bench fix c872817a), so the rerun shows it |
| 11 A model with other options | T-B10-01, -10, -16 (halves on `--tx locked` or `--tx unlocked`) | the model started with that option: no gap, only a second instance |
| 12 Not modelled | T-B10-04 (a PTT packet that crosses the arm confirmation) | a model that can reorder its sockets, or the emulator: blocked there in the dedd9601 count (TX locked until the calibration set is complete), so it waits on the radio or on a keying build that runs it |
| 14 The test's own scope | T-B10-13 (SEND at a fault entry, judged with A3.5), T-B10-36 (byte 5 judged while keyed) | nothing: no gap |

Other tests on the transmit path with parts in tb's list: T-B11-04 (group 12, sequence gaps on
port 1029; judged since tb 2b0db62, pass 11/11) and T-B5-23 (groups 10 and 12, a
DHCP renewal and `hp_gap_max_us`; GET_STATS lists it since tb 1291db3, still
reported only). In the dedd9601 count T-B11-04 passes and T-B5-23 ends in an error (a bench fixture call over its time limit, not evidence either way; bench fix c872817a).

## 5. Open

- T-B10-01: whether ON8ST agrees that it applies to no r1.0 build (0036), and so is not part of
  M4's evidence.
- The catalogue was built from spec/draft 2fc2667. Test text changed since then (0084 to 0108
  are proposed and not applied here; editorial changes up to 6c020c1) is not reflected in its
  targets and pending values.
- A decision on what closes M4, if ON8ST wants one like 0092 for M3.

## 6. The counted emulator run 85a2c31 (2 Dec 2026)

As relayed by the openg7250 session: of the run's 223 tests (149 pass, 1 fail, 56 skip, 17 blocked),
the B10 chapter gives **10 pass, 2 skip, 7 blocked**, with no fail and no error. Those are the
tests that run on the emulator target. Their needs-radio tests run on the reference model (section
3). The 14 proposed emulator tests (Annex X3; T-B10-E01 to -E05 among them) skip: they need the TX
path (M4). The run's one fail is outside B10 (T-B5-12, fixed in fw/v2 189be1f).

Section 3's table is on the reference model (57629d6d since 2026-12-25). Per test (emu's list, 2 Dec):

| Status | B10 tests |
|---|---|
| pass (10) | T-B10-03, -08, -19, -41, -42; T-B10-L01, -L07, -L09, -L11, -L13 |
| skip (2) | T-B10-01 (not applicable, as on the reference model), T-B10-16 (passes on the reference model) |
| blocked (7) | T-B10-18, -33, -43, -44, -45, -46, -47 (`tx` bit 4 = 0: they key, or need a key) |
| skip, proposed (5) | T-B10-E01 to -E05 (need the TX path) |

The catalogue's needs-radio T-B10 tests are not in an emulator run; they count on the reference
model (section 3).

The dedd9601 count's B10 rows (section 8 for the reasons and what changed since):

| Status | B10 tests |
|---|---|
| skip (2) | T-B10-01, T-B10-48 |
| pass (20) | T-B10-03, T-B10-08, T-B10-16, T-B10-19, T-B10-33, T-B10-41, T-B10-42, T-B10-43, T-B10-45, T-B10-46, T-B10-49, T-B10-50, T-B10-52, T-B10-53, T-B10-54, T-B10-L01, T-B10-L07, T-B10-L09, T-B10-L11, T-B10-L13 |
| blocked (5) | T-B10-04, T-B10-18, T-B10-39, T-B10-40, T-B10-47 |
| fail (7) | T-B10-13, T-B10-44, T-B10-51, T-B10-55, T-B10-56, T-B10-57, T-B10-58 |

## 7. Keyed emulator runs on the 0129 build (from 2026-12-09)

0129 (accepted 2026-12-09) lets fw build an emulator-only test build that keys (`emu-keys`).
Its keyed emulator runs count for 0109 item 1, as the reference model's runs on simulated Annex P
values do; never for item 2, which needs a release build on the radio after 0093. Each run is
named here with: the fw commit, the `emu-keys` feature, the simulated values used (board values
and HIS pin facts), and that a release build differs only by the feature.

One row per run, filled from the run's report (Annex P "Emulator test builds": commit, feature,
simulated values, and that a release build differs only by the feature):

| Run (date, counted or not) | Image: fw commit, feature | Simulated values: tb table commit; pin facts fw commit | Bench (tb) and emulator (emu) commits | Rows judged | Result (pass, part, fail, skip per row) | Evidence for | Not evidence for |
|---|---|---|---|---|---|---|---|
| Keyed trials (2026-12-12, not counted: trials) | fw/v2-m3 a0558f5b, `emu-keys` | tb c11b2b6; fw-m3's pin facts (E-PINS, fw/v2-m3 89f8af03) | tb d7792204 then 2ec3ddd8, emu 91807b0e then 397b7123 | T-A3-74, T-A3-80 | T-A3-74 pass, 21 of 21 (the image keyed: PA bias, T/R lines to TX, chain A enabled); T-A3-80 fail, 11 of 12 (`rf_off.fail` fired, `FAULT` 19 class 2, bias and RX levels back; the logged steps missing from `READ_LOG`, being fixed in the image) | 0109 item 1 in part (as trials, not counted) | 0109 item 2; any value measured on the radio; the release build's own key path on the radio; T-A3-80 until its log steps pass |
| The dedd9601 count (2026-12-24 to 25, counted) | fw/v2-m1 dedd9601: ek (`emu-keys`, image hash 33a1c6ccbcbc7074…) and kd (`emu-keys` with `emu-ddc0`, 841a2808fc3cd386…) | as for the `emu-keys` builds below (tb's table; the build's pin facts) | tb/v1.1 d4883c61, emulator 83699d52 | the 52 rows run on ek or kd | pass 31; not pass: T-A1-24 skip; T-A1-25 skip; T-A1-30 fail; T-A1-35 fail; T-A1-96 skip; T-A3-13 skip; T-A3-51 skip; T-A3-76 fail; T-A3-79 fail; T-A3-81 error; T-B10-13 fail; T-B10-44 fail; T-B10-51 fail; T-B10-55 fail; T-B10-58 fail; T-B11-13 skip; T-B5-16 skip; T-B5-17 skip; T-B6-09 fail; T-B8-01 skip; T-B9-01 fail (reasons: section 8 for B10, B9 and T-B6-09; `analysis/m3-evidence.md` section 10 for A3, B5 and B11; T-A1-30 and T-A1-35 an address renewal and a calibration change accepted while keyed, both after the restart that 68872e55 removes; the skips of A1, B8 and B11-13 bench limits of this run) | 0109 item 1 for the passing rows | 0109 item 2; any value measured on the radio; the fixed image (the rerun) |

A release build differs from the run's image only by the `emu-keys` feature: each row states it,
or names what else differs.

Simulated P-RF-3 of the threshold-mode keying build (0150 (a), ON8ST 2026-12-22; Annex P
"Emulator threshold-mode keying build"): mode 0, `P_rf_off` 1000 mW, `t_rf_off` 30 000 µs, encoded
`00 000003E8 00007530`. These are tb's reference-model values (tb, 2026-12-22, relayed directly
and to the openg7250 session): the model's RF-gone constants `P_RF_OFF_MW` 1000 and `T_RF_OFF_US`
30 000 (`product/refmodel/src/rfpath.rs` lines 20–21, since c2f1385f) and the mode-0 setting
`mode0:1000` that tb's threshold-mode rows run the model with (`testbench/testbench/t_reset_rf.py`;
the model's `--build-prf3`, since a9d3a82d), on tb/v1.1. Since tb/v1.1 ab3a304b (gate review 266)
both builds' values sit in one file, `testbench/testbench/encodings.py`: `P_RF_3_MODE0` (mode 0,
this build; `t_reset_rf.threshold_mode` sets the model from it, and tb's unit tests check it
against the model's constants) beside `P4["P-RF-3"]` (mode 1, `01 00000000 00007530`, the
`emu-keys` builds, unchanged since 7f9ee5f9); tb/v1.1 c0c723ac imports spec a2001de1 (gate review
267). Checks: `P_rf_off` above 0 (the mode-0 rule); the set's P-SEN-3 threshold,
500 mW, not above it (0119); `t_rf_off` + `t_settle` = 50 ms, under 98.75 ms. `t_rf_off` is the
simulated decay bound, the same 30 ms as mode 1's guard time, not a measured one. Every other
value is the `emu-keys` build's below. The rows it serves (T-A1-36, -37, -41, -49) need from the
emulator its stated P-RF-3 (`mode0:1000`) and forward power held at 5000 mW from before the unkey
through the wait, released when the row ends the decay (tb).

Simulated values of the `emu-keys` build. The Annex P values are tb's table of simulated values
of the reference model, shared with this build (tb/v1.1 c11b2b6; fw-m3's build values checked
against it on 2026-12-10). It holds the calibration-set values (P-SEN-1 to -6, P-PWR-1 to -5,
P-RF-2, P-RF-3, P-TIM-1, P-TIM-2, P-RX-2) and the board values the build holds: P-RF-1 (each
`tx_band` entry its own relay state), P-RF-4 (attenuator steps 0, 10 and 20 dB, start 0 dB),
P-ANT-1 (default antenna 1, valid 1 to 2, the default again at every start and for another
host) and P-ATU-1 (tune power 10 W, tune time 11 s); P-RF-5, P-TX-1 and P-SYS-9 have no
simulated value. A run named in the table above cites the table's commit, not a copy here. Two
things the table leaves out, because the model has no pins and no chain A word, come from fw-m3
(2026-12-10):
- **Chain A TX filter bits:** band *i* gets bit `min(i, 6)` (`CHAIN_A_BITS`), so bands 6 to 9
  share bit 6. A band change between two of them moves no chain A relay in this build, and a run
  shows nothing on chain A for it. Tests that judge a relay change on chain A (T-A3-75, T-A3-76,
  T-B10-32, T-B10-39) must use a change that involves a band below 6, or one of bands 6 to 9
  against a band below 6; a change among bands 6 to 9 judges only that no relay moved. On the
  radio each band has its own measured bit (0.7-1, step 3b).
- **The simulated HIS pin facts** (E-PINS), as fw-m3 states them (fw/v2-m3 89f8af03, against
  the HIS at his/next 27a96e7a; relayed by the openg7250 session, 2026-12-10). In `emu-keys` the
  key sequence's facts are `emu_keys::FACTS`; in a release build each of them is absent, so the
  release keys nothing until the HIS settles them. Each stands in for one open HIS fact:
  1. PA10 enabled at each key and disabled at each unkey (`chain_a_oe_per_key`). Stands in for
     HIS 85: raising PA10 drops all of chain A's outputs together (HYPOTHESIS; HIS question 3).
  2. The RX attenuator during TX left as it is, no chain B write (`rx_attenuator_tx`). Stands in
     for HIS 85: chain B's preamplifier and attenuator selectors at their transmit value while
     transmitting (PROBABLE; the chain B bit meanings MEDIUM to HYPOTHESIS). A compile-time check
     stops a release fact without the write.
  3. SEND as a logged step with no pin (`SendLine::Fpga`). Stands in for HIS 85: one of PC7, PF6,
     PH11 is likely the rear SEND output, which one is open (HYPOTHESIS).
  4. The FPGA transmit enable as byte 0, bits 0x01, a logged step with the bus gate closed
     (`fpga_tx_enable`). Stands in for HIS 80: the configuration frame carries a transmit enable
     (PROBABLE), in byte 0 (PROBABLE), its bits not known.
  5. The bias settle time 1 ms (`bias_settle_us`). Stands in for HIS 85: not known (HIS-12, a
     radio check; A3.9a item 4).

  Kept from the HIS, not simulated: PB14 and the bias DAC channels 2, 7, 8 (VERIFIED); PA10 and
  chain A bit 7 as the T/R bit (bit 7 set in transmit, PROBABLE); the T/R line levels in
  transmit, PF4 low and PF6, PC7, PH11 high (PROBABLE).

  Also simulated, outside those facts: the chain A filter bits above (P-RF-1); the RF delay
  (DUC-specific byte 13) a no-op, so SEND to RF is 0 on the emulator; the RF off write a no-op
  whose result is an emulator word the T-A3-80 fixture sets. Tests that judge SEND's pin, the RF
  delay or the bias settle on the emulator judge only the order of the logged steps, not a pin
  or a time from the HIS.

## 8. Counted runs after 85a2c31, the dedd9601 count and the rerun (2026-12-25)

Counted emulator runs after 85a2c31, as `analysis/r1.0-pr-checklist.md` section 4 records them
(totals over all chapters; no per-row list on this page for them):

| Run | Image (fw/v2-m1) | Emulator, bench | Result |
|---|---|---|---|
| 2026-12-20 | 3683aa56 | emulator 535c02bd, tb/v1.1 48b18d20 | 325: pass 200, fail 2, skip 93, blocked 29, error 1; the two fails (T-A1-26, T-A3-13) not evidence against the firmware, both passed when rerun alone |
| 2026-12-21 | f7a89436 | emulator e4c933ee, tb/v1.1 5d8a39a0 | 326: pass 201, fail 0, skip 95, blocked 29, error 1 (T-B3-36, not evidence against the firmware) |
| 2026-12-24 to 25 (the dedd9601 count) | dedd9601 (repro, ek, dd, kd) | emulator 83699d52, tb/v1.1 d4883c61 | 323: pass 237, fail 18, skip 40, blocked 24, error 4 (per row below) |
| the rerun | 6185106c or later | pending | **pending** |

**What the dedd9601 count touched**, as the fw and tb commits that came from it name it (fw/v2-m1
and tb/v1.1, 2026-12-25). A row named here is not a recorded pass or fail of dedd9601: its result
is in the per-row table below, and its evidence is the rerun.

Image fixes on fw/v2-m1 (openg7250's fixes (1) to (5); the rerun judges them):
- T-A3-76: the relays wait until SEND is released at an unkey (8076a607; A3.9a items 1 and 4).
  On dedd9601 the key's latch wrote the relay word with the T/R lines still at TX, back at RX
  about 1 ms later (emu's reading, tb 99f92c29); a likely image finding under the spec's SEND
  text of 77b16ffd to 8686ac46 (A3.6 after Table A3-6b).
- T-A3-79: a key that fails on the board at its key reports unkey reason 5 when the fault entry
  drops the arm (f2d99291).
- T-B10-51 case (1) and break-in: a latched first dot sent whole (2927adea).
- T-B9-01: keyed, every check of port 1027 is a status check too (6185106c).
- B10.7 "DDC0 beside a DUC stream" item 2, armed and unkeyed (T-B6-09's armed sub-run): DDC0
  keeps the bus first (dbaae19c, tests only).
- T-A1-30 and T-A1-35: restarted on dedd9601 with "restart: stop keyed-stall"; the keyed-stall
  backstop no longer trips in the firmware's own wait for RF gone (68872e55; A3.6 "Stall while
  keyed", 0147 (b)).

Bench fixes on tb/v1.1 (c872817a, bce46b76, de372664, 6c36e6c2, 76841957): T-B5-23, T-A2-07,
T-B11-17, T-B11-18, T-B10-44, T-B10-51 (3), T-A1-35, T-B10-13 and T-B6-09's `GET_STATS`
(c872817a); T-A1-30 and T-A1-35 fail on a reset after the event (bce46b76, gate review 290 F1);
T-B10-58's top-up paced (de372664; the count showed `gap_1029` +2); T-B10-55's detail after the
unkey (6c36e6c2); T-B6-09 and T-B10-55 to -57 counting the skips between the image's own
`GET_STATS` answers (76841957; spec db509927, 46a2cabe).

Spec changes the rerun is judged by (spec/draft up to 3f96443e): T-B6-09's marks and window
(617728e1, db509927, 46a2cabe), its armed sub-run (7a312051), B10.7 item 1's keyed interval from
the key sequence's first step (db509927), SEND until P-SYS-8 (77b16ffd, 00cf93c9, 8686ac46), and
0152 (i): `ddc0_keyed_max` 0 for r1.0, so T-B10-55's second half and T-B10-58 stay open after
r1.0 (25745a9d).

For M4 this leaves, as of 2026-12-25:
- **Emulator:** section 6 shows 85a2c31's B10 statuses and, below, the dedd9601 count's; section
  7's table holds the 2026-12-12 trials and the count's keyed builds; the rerun's row is to come. On the rerun: T-B10-51, T-B10-44 and T-B10-43 to -46 (the
  keyer on TIM7), T-B10-13, T-B10-55's first half, T-B10-56, -57; T-B10-55's second half and
  T-B10-58 are run but not needed for r1.0 (0152 (i)). The keyed DUC stream at 192 ksps within
  port 1029's 2 ms bound waits on fw-m4's cost work (0152 (a)). The threshold-mode build's rows
  (T-A1-36, -37, -41, -49; 0150 (a)) wait on its image.
- **Reference model:** section 3 counts tb/v1.1 57629d6d (the recount, jobs my362csg and
  my3ayoyf): every result that counts as at 70476ff, 0 fails once the timing rows pass in the
  quiet rerun.
- **Radio:** every needs-radio T-B10 test, after the freeze rule, 0093 and M3 closed (section 1);
  the key sequence's pin facts (SEND's line among them, P-SYS-8; the radio-day list section 3).

**The dedd9601 count, per row** (filled 2026-12-25 from emu's per-row report of 2026-12-25 in bench
terms, read and copied by the openg7250 session; not from a branch; the copy is kept at
`.work/dedd9601-count-matrix.md` at the repository root, local, not tracked): fw/v2-m1 dedd9601 in
four image builds, repro (the plain image), ek (the keying build), dd (the DDC0 build) and kd
(both); emulator 83699d52, tb/v1.1 d4883c61; run 2026-12-24 to 25; the 14 run ids: fw-dedd960-d488-soft, fw-dedd960-d488-quiet, fw-dedd960-d488-qtimed, fw-dedd960-ek-d488-b1q, fw-dedd960-ek-d488-b1, fw-dedd960-ek-d488-b1-t522, fw-dedd960-dd-d488-b2, fw-dedd960-dd-d488-b2-t522, fw-dedd960-dd-d488-b2-b609, fw-dedd960-dd-d488-b2-duc, fw-dedd960-kd-d488-b3, fw-dedd960-kd-d488-b3-b609, fw-dedd960-kd-d488-b3-duc, fw-dedd960-dd-d488-b7. A build part's result replaces the
repro result for its id; the DUC FIFO reruns on the emulator's timed bus replace the untimed
skips of T-B10-55 to -57; an id run on two builds takes the worse status; the measurement-build
part (T-A1-104, -109, -111) is not counted. Totals: 323 rows, 237 pass, 18 fail, 40 skip, 24
blocked, 4 error. A fail or error here is the row as dedd9601 and tb d4883c61 judged it; the
"Since" column names what changed after it, and the rerun on 6185106c or later is the evidence.

Outside this page's sets, the count's other non-pass rows with an owner named (openg7250,
2026-12-25): T-A1-14 and T-B3-06 fail on the emulator's start race (the bench's first datagram
came before the radio had opened its ports), not on the image; emu owns the fix, a ready check
that waits for the ports to be open. T-B6-09 at 96 ksps beside the owner's DUC stream (the image
stopped streaming) is the sample-ready (DRDY) hang, under emu's probe (H1, H2', H5) with fw-m4
analysing; it reruns on 6185106c.

B10, B9 and T-B6-09: 41 rows; pass 24: T-B10-03, T-B10-08, T-B10-16, T-B10-19, T-B10-33, T-B10-41, T-B10-42, T-B10-43, T-B10-45, T-B10-46, T-B10-49, T-B10-50, T-B10-52, T-B10-53, T-B10-54, T-B10-L01, T-B10-L07, T-B10-L09, T-B10-L11, T-B10-L13, T-B9-02, T-B9-05, T-B9-06, T-B9-07.

| Test | dedd9601 (status, build: reason as recorded) | Since (commits that bear on it; the rerun judges) |
|---|---|---|
| T-B10-01 | skip (repro): applies only to a firmware without transmit; this one has transmit | — |
| T-B10-04 | blocked (repro): waits for the radio's calibration and measurement values (transmit stays locked until the calibration set is complete) | — |
| T-B10-13 | fail (ek): at disarm, SEND was asserted at the key before RF | bench c872817a |
| T-B10-18 | blocked (repro): waits for the radio's calibration and measurement values (transmit stays locked until the calibration set is complete) | — |
| T-B10-39 | blocked (repro): waits for the radio's calibration and measurement values (transmit stays locked until the calibration set is complete) | — |
| T-B10-40 | blocked (repro): waits for the radio's calibration and measurement values (transmit stays locked until the calibration set is complete) | — |
| T-B10-44 | fail (ek): first key-on came 1091 ms after the press (limit 5 ms) | bench c872817a |
| T-B10-47 | blocked (repro): waits for the radio's calibration and measurement values (transmit stays locked until the calibration set is complete) | — |
| T-B10-48 | skip (repro): needs the pa.detector fixture, not offered on the emulator | — |
| T-B10-51 | fail (ek): in break-in the dot keyed the transmitter | image 2927adea; bench c872817a (case 3) |
| T-B10-55 | fail (kd): DDC0 at 192 ksps around a key and resume: the skips were not all counted in rx_lost, rx_late did not rise | judged by T-B6-09's marks before spec 617728e1 (rx_late only for late services) and before the GET_STATS window (db509927, 46a2cabe); bench 22dd8856, 79ce00ac, 76841957, 6c36e6c2 |
| T-B10-56 | fail (dd): DDC0 at 192 ksps beside the DUC stream, unkeyed: rx_lost rose by fewer than the packets skipped, rx_late did not rise | as T-B10-55 (fw-m4: rx_lost equals the skips between the image's own answers, 625 for 625); bench 76841957 |
| T-B10-57 | fail (dd): DDC0 at 192 ksps beside the DUC stream with transmit locked: rx_lost rose by fewer than the packets skipped, rx_late did not rise | as T-B10-55; bench 76841957 |
| T-B10-58 | fail (kd): a status packet showed a receive loss while the I&Q feed was moved ahead mid-transmission | bench de372664 (the top-up paced); not needed for r1.0 (0152 (i)) |
| T-B6-09 | fail (dd, kd): 96 ksps beside the owner's DUC stream: no packets in the 2 s window (the image stopped streaming) | bench c872817a (GET_STATS), 76841957; image dbaae19c is tests only; the stopped stream is the DRDY hang, under emu's probe (H1, H2', H5) with fw-m4 analysing, rerun on 6185106c |
| T-B9-01 | fail (ek): keyed with the DUC I&Q feed: gaps up to 2.28 ms (limit 2 ms), 320 over the 1 ms period | image 6185106c |
| T-B9-04 | skip (repro): a fault, limit, sensor or ATU change needs a fixture | — |
