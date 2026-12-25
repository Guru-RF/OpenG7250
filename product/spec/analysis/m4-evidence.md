# M4 evidence (status report)

> **Update 2026-12-05:** ON8ST accepted every proposed decision 0084–0115 as the answer sheet
> recommends (spec/draft bc0335a; (a) throughout, except 0094 (b), 0113 (c), 0114 (b), 0115 (a)),
> and the 14 emulator tests are numbered (T-A3-E01..E09 → T-A3-69..77, T-B10-E01..E05 →
> T-B10-49..53). Where this file calls those decisions or tests "proposed", they are now accepted
> and in force; the proposed Annex P encodings are in Table P-1.

- Status: analysis, 2026-12-01, with the 70476ff results; the counted emulator run 85a2c31 added
  2026-12-02 (section 6, per test); the runs after it, the dedd9601 count and the rerun added
  2026-12-25 (section 8; the count's per-row results and the rerun's figures pending). Changes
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
    unlocked and locked, fresh; 1 Dec 2026, sent by tb directly), for every B10 test.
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
| In the counted emulator run 85a2c31 (2 Dec), B10 | 10 pass, 2 skip, 7 blocked (section 6) |
| In the counted runs after it, the dedd9601 count and the rerun | section 8: totals only; per row and the rerun pending |

Every v1.0 T-B10 test has a body. Each part is a gap of section 4; no T-B10 test fails where it
counts.

## 3. The 50 v1.0 tests

"Reference model" is the result at 70476ff that counts: the unlocked instance, the locked one
for a TX-locked test (T-B10-41, -42, -L01, -L07, -L11), both for T-B10-10. "Part on the model" is
tb's group and part, "none" where tb's list names no part. The last column is what the radio
run needs beyond the gates of section 1, from the catalogue.

| Test | Subject (spec, shortened) | Target | Body (28980de) | Reference model | Part on the model (tb group) | On the radio later: needs |
|---|---|---|---|---|---|---|
| T-B10-01 | With `tx` bit 1 = 0, no arm is accepted and nothing keys. | emulator | yes | skip (not applicable: the claim is about a build without TX; r1.0 reports `tx` bit 1 = 1, 0036) | 11: its second case on `--tx locked` | — |
| T-B10-02 | An arm with the correct `token XOR ARM_MAGIC` is confirmed by … | needs-radio | yes | pass | none | — |
| T-B10-03 | Each arm precondition of B10.2 item 3, when violated, rejects the arm … | emulator | yes | pass | none | — |
| T-B10-04 | A PTT bit already 1 at confirmation does not key; a later 0→1 edge … | needs-radio | yes (whole) | part | 12: a PTT packet that crosses the arm confirmation (the model handles its sockets in order) | — |
| T-B10-05 | A stale token from an earlier arm or session does not arm. | needs-radio | yes | pass | none | — |
| T-B10-06 | An arm without `TX_MODE_CLASS` is rejected with `NO_MODE_CLASS`; with … | needs-radio | yes (whole) | part | 4: the AM carrier and PEP settling "within 200 ms" | values P-PWR-3 |
| T-B10-07 | While keyed, no High Priority packet for 500 ms (or the written … | needs-radio | yes | pass | none | — |
| T-B10-08 | `KEYED_TIMEOUT` values above 500 ms or below 100 ms are not accepted. | emulator | yes | pass | none | — |
| T-B10-09 | Continuous TX for 5 min (or the stricter value) unkeys and keeps the … | needs-radio | yes | pass | none | fixtures time.scale |
| T-B10-10 | A DUC rate other than 192 or bits other than 24 refuses TX IQ and … | needs-radio | yes (whole) | pass (both instances, each judging the half the other cannot) | 11: the 14-before-3 half on `--tx locked`, the 3, 4 and EER half on `--tx unlocked` | — |
| T-B10-11 | With TX source PTT and CW select clear (DUC-specific byte 5 bit [1] = … | needs-radio | yes | pass | none | values P-TIM-2 |
| T-B10-12 | A TX request with DUC0 outside the transmit ranges does not key. | needs-radio | yes | pass | none | — |
| T-B10-13 | SEND is asserted only while armed and keyed, before RF, and released … | needs-radio | yes (whole) | part | 9: `hw.trace` pa_dac (0088, proposed); 14: SEND released at a fault entry, judged with the faults of A3.5 | fixtures hw.observe |
| T-B10-14 | `ATU_TUNE` without arm does not tune; with arm it tunes within its … | needs-radio | yes (whole) | pass | none | — |
| T-B10-16 | A `KEYED_TIMEOUT` write outside 100–500 is rejected with `BAD_VALUE`; … | emulator | yes (whole) | pass | 11: on a locked model | — |
| T-B10-17 | DUC-specific byte 5 bit [0] (EER) set refuses TX IQ with reason 12. | needs-radio | yes | pass | none | — |
| T-B10-18 | DUC-specific bytes 14–15 = 0 and byte 16 = 0 are read as 192 ksps and … | emulator | yes | pass | none | — |
| T-B10-19 | `TX_MODE_CLASS` values 0 and above 4 are rejected; the class returns … | emulator | yes | pass | none | — |
| T-B10-20 | A repeated correct arm write while armed is answered and does not … | needs-radio | yes | pass | none | — |
| T-B10-21 | DUC I&Q from a source other than the owner's IP address and port … | needs-radio | yes (whole) | part | 8: DUC I&Q from another IP address (another port is judged) | — |
| T-B10-22 | `ATU_TUNE` = 1 while not armed is rejected with `NOT_ARMED` and does … | needs-radio | yes | pass | none | — |
| T-B10-23 | During ATU tuning a PTT edge neither keys nor ends the tune; no High … | needs-radio | yes | pass | none | — |
| T-B10-24 | With TX source PTT, CW select clear and `TX_MODE_CLASS` = 2 (CW), a … | needs-radio | yes (whole) | part | 1: source KEY, no underrun check | values P-TIM-2 |
| T-B10-25 | General byte 58 bit [0] cleared while keyed unkeys with `TX_STATE` … | needs-radio | yes | pass | none | — |
| T-B10-26 | With byte 5 bit [0] set, a dash bit held at 1 for 720 ms is not cut; … | needs-radio | yes (whole) | pass | none | — |
| T-B10-27 | A `TX_MODE_CLASS` write with another value while keyed unkeys first … | needs-radio | yes | pass | none | — |
| T-B10-28 | `ATU_TUNE` = 1 while a tune cycle runs is a no-op and the cycle … | needs-radio | yes | pass | none | — |
| T-B10-29 | With byte 5 bit [0] clear, bits [1] and [2] never key; with bit [0] … | needs-radio | yes | pass | none | — |
| T-B10-30 | After a tune cycle that fails, is aborted or ends by a takeover, the … | needs-radio | yes (whole) | part | 8: a tune cycle ended by a takeover | — |
| T-B10-31 | `ATU_TUNE` = 1 repeated 100 ms after a cycle ended is a no-op … | needs-radio | yes | pass | none | — |
| T-B10-32 | With TX source PTT, CW select clear and no DUC I&Q at the key, the … | needs-radio | yes (whole) | part | 4: the DUC gets zero samples while the FIFO is empty | values P-RF-3, P-RF-2, P-TIM-2 |
| T-B10-33 | With CWX selected and keyer speed 20 wpm: with iambic set, both bits … | emulator | yes | pass | none | values the full calibration set; fixtures key.log |
| T-B10-34 | Break-in clear, CW selected, armed: a PTT 0→1 edge keys (T/R relay, … | needs-radio | yes (whole) | part | 1: KEY closures forming RF, a closure held at the PTT edge; 4: the element's trailing ramp at the PTT release | fixtures hw.observe |
| T-B10-35 | Break-in clear, armed, no PTT: KEY closures and CWX paddle edges form … | needs-radio | yes (whole) | part | 1: KEY closures and their report in status byte 4 | — |
| T-B10-36 | Break-in set, armed: inside a PTT transmission a KEY closure or CWX … | needs-radio | yes (whole) | part | 1: a KEY closure inside a PTT transmission; 14: the byte 5 change judged while still keyed | — |
| T-B10-38 | With TX source PTT and CW select clear, a DUC-specific packet with … | needs-radio | yes (whole) | pass | none | — |
| T-B10-39 | With break-in clear, CW selected and `t_settle` 20 ms (reference … | needs-radio | yes | pass | none | values P-RF-2 |
| T-B10-40 | With break-in clear, CW selected and no element, a PTT bit held by … | needs-radio | yes | pass | none | — |
| T-B10-41 | With record `tx` bit 1 = 1 and bit 4 = 0 (transmit parameters of … | emulator | yes | pass (locked; fails by design unlocked) | none | — |
| T-B10-42 | With record `tx` bit 4 = 0, DUC I&Q from the owner is discarded and … | emulator | yes | pass (locked; fails by design unlocked) | none | fixtures hw.observe |
| T-B10-43 | With CWX, iambic set, *S* = 20 wpm and *W* = 50: a held dot paddle … | emulator | yes | pass | none | values the full calibration set; fixtures key.log |
| T-B10-44 | Weight: at *S* = 20 wpm, *W* = 66 gives dot marks of 79.2 ms with … | emulator | yes | pass | none | values the full calibration set; fixtures key.log |
| T-B10-45 | Strict character spacing: with bit [6] set, a paddle pressed 1.5 *T* … | emulator | yes | pass | none | values the full calibration set; fixtures key.log |
| T-B10-46 | Iambic, dash paddle held: (a) dot paddle also pressed during the dash … | emulator | yes | pass | none | values the full calibration set; fixtures key.log |
| T-B10-47 | An ATU tune cycle (reference model with a complete calibration set) … | emulator | yes | pass | none | values the full calibration set |
| T-B10-L01 | TX frozen: record `tx` reads bit 0 = 1, bit 1 = 1 (0036), bits 2 and … | emulator | yes | pass (locked; fails by design unlocked) | none | — |
| T-B10-L07 | TX frozen: `ATU_TUNE` = 0 from the owner is accepted as a no-op, … | emulator | yes | pass (locked; fails by design unlocked) | none | — |
| T-B10-L09 | TX frozen: `TX_MODE_CLASS`, `KEYED_TIMEOUT`, `LIMIT_TX_TIME` and … | emulator | yes | pass | none | fixtures hw.observe |
| T-B10-L11 | TX frozen: the HIS 85 safe state is held, traced from power-on, … | emulator | yes | pass (locked; fails by design unlocked) | none | fixtures hw.observe, power.cycle, net.hosts |
| T-B10-L13 | TX frozen: `TX_STATE` bit 4 (PA disabled by the host) reads 1 while … | emulator | yes | pass | none | — |

## 4. What is missing to show it, by gap

| Gap (tb group) | Tests and their part | Shown by |
|---|---|---|
| 1 The KEY input | T-B10-24, -34, -35, -36: KEY's half of each rule; the KEY pin is not in v1.0 (0030), the bodies run the CWX half | not needed for v1.0; on the emulator or the radio if KEY comes in |
| 4 The PA's time course | T-B10-06 (AM carrier and PEP settling within 200 ms), T-B10-32 (zero samples while the FIFO is empty), T-B10-34 (the trailing ramp at the PTT release) | a model PA with a time course and sample values, the emulator, or the radio after Annex P |
| 8 A second bench host | T-B10-21 (DUC I&Q from another IP address), T-B10-30 (a tune cycle ended by a takeover) | a bench with a second host or address (`net.hosts`) |
| 9 Emulator-only fixtures | T-B10-13 (`hw.trace` pa_dac, 0088 proposed) | the emulator |
| 11 A model with other options | T-B10-01, -10, -16 (halves on `--tx locked` or `--tx unlocked`) | the model started with that option: no gap, only a second instance |
| 12 Not modelled | T-B10-04 (a PTT packet that crosses the arm confirmation) | a model that can reorder its sockets, or the emulator |
| 14 The test's own scope | T-B10-13 (SEND at a fault entry, judged with A3.5), T-B10-36 (byte 5 judged while keyed) | nothing: no gap |

Other tests on the transmit path with parts in tb's list: T-B11-04 (group 12, sequence gaps on
port 1029; judged since tb 2b0db62, pass 11/11) and T-B5-23 (groups 10 and 12, a
DHCP renewal and `hp_gap_max_us`; GET_STATS lists it since tb 1291db3, still
reported only).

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

Section 3's table stays on the reference model (70476ff). Per test (emu's list, 2 Dec):

| Status | B10 tests |
|---|---|
| pass (10) | T-B10-03, -08, -19, -41, -42; T-B10-L01, -L07, -L09, -L11, -L13 |
| skip (2) | T-B10-01 (not applicable, as on the reference model), T-B10-16 (passes on the reference model) |
| blocked (7) | T-B10-18, -33, -43, -44, -45, -46, -47 (`tx` bit 4 = 0: they key, or need a key) |
| skip, proposed (5) | T-B10-E01 to -E05 (need the TX path) |

The catalogue's needs-radio T-B10 tests are not in an emulator run; they count on the reference
model (section 3).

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
| after 2026-12-23 (the dedd9601 count) | dedd9601 | emulator and bench as openg7250's report names them | **pending here**: done, but no per-row result reached this session; the rows it touched are below |
| the rerun | 6185106c or later | pending | **pending** |

**What the dedd9601 count touched**, as the fw and tb commits that came from it name it (fw/v2-m1
and tb/v1.1, 2026-12-25). A row named here is not a recorded pass or fail of dedd9601: its result
is the count's report, still to be filled in, and its evidence is the rerun.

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
- **Emulator:** section 6 still shows 85a2c31's B10 statuses and section 7's table holds the
  trials of 2026-12-12 only; the keyed rows of the later counted runs are to be entered in section
  7's table from their reports (image, feature, simulated values, rows, results), the dedd9601
  count's and the rerun's included. On the rerun: T-B10-51, T-B10-44 and T-B10-43 to -46 (the
  keyer on TIM7), T-B10-13, T-B10-55's first half, T-B10-56, -57; T-B10-55's second half and
  T-B10-58 are run but not needed for r1.0 (0152 (i)). The keyed DUC stream at 192 ksps within
  port 1029's 2 ms bound waits on fw-m4's cost work (0152 (a)). The threshold-mode build's rows
  (T-A1-36, -37, -41, -49; 0150 (a)) wait on its image.
- **Reference model:** section 3 counts tb/v1.1 70476ff; the recount is tb's after its
  reference-model change.
- **Radio:** every needs-radio T-B10 test, after the freeze rule, 0093 and M3 closed (section 1);
  the key sequence's pin facts (SEND's line among them, P-SYS-8; the radio-day list section 3).
