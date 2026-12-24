# What the reference model cannot judge

Every part the bench names on the reference model, and every skip a model run gives, is grouped below by the model gap
behind it. Each group lists the tests it blocks. This is the list for spec's M3 and M4 evidence: a row that passes on
the model passes on what the model can show, and the groups here are what the emulator or the radio must still show.

**Source.** Two runs of every bench test (300 ids, 271 bodies) on tb/v1.1 70476ff, model built from 52eb4aa and
later:
- one on `--tx unlocked` (U);
- one on `--tx locked` (L);
- each fresh, with each test's own parts recorded from `Ctx.parts`, not parsed from the reason text.

**Reading it.**
- A test marked *whole* has no pass while one of its parts stands.
- A plain skip judges nothing on the model.
- A part that is out of date is marked **stale**; the follow-ups section lists them.

MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.

## 1. The KEY input (hw.input on the KEY pin)

The model takes no KEY closure, so KEY's half of every rule is unshown. The KEY pin of HIS-17 is not in v1.0
(0030); the bodies run the CWX half.

| Test | Part |
|---|---|
| T-A2-14 (U, L) | KEY keys nothing after a takeover |
| T-B10-24 | source KEY: no underrun check |
| T-B10-34 | KEY closures forming RF; a closure held at the PTT edge |
| T-B10-35 | KEY closures and their report in status byte 4 |
| T-B10-36 | a KEY closure inside a PTT transmission |

## 2. The receiver

The model has no receiver. Its DDC0 samples are zero, and no fixture shows the frequency DDC0 or DUC0 is tuned to.

| Test | Part |
|---|---|
| T-B6-11 (U, L) | a tone at +delta, I before Q: part skip |
| T-B6-12 (U, L) | full-scale positive and negative samples: part skip |
| T-B6-28 (U, L) | the P-RX-2 route at every rate: part skip; the drill's steps are parts |
| T-B3-15 (U, L) | DDC0 tuned within the hardware clock's resolution |
| T-A3-08 | the retuned DUC0 frequency in use |
| T-B11-05 (named skip) | a forced RX overrun: no fixture forces one. An overrun needs DDC0 to stream, which waits on P-RX-2 on every target; the rx.overrun fixture comes up again when DDC0 is offered (the body is ready for `rx.overrun {ms}`) |

The tone, sign and format logic of T-B6-11, -12 and -28 is unit-tested (unit/test_radio_bodies.py). It judges on
the radio with a generator (params tone_offset_hz).

## 3. P-SEN and P-PWR values (calibration that only the unit gives)

| Test | Part |
|---|---|
| T-B9-03 (U, L) | conversion with the record constants: part skip until P-SEN-1 |
| T-A3-12 | a spike shorter than the PA temperature filter: the model has no filter (P-SEN-4) |
| T-A1-28 (L) | S2 (tag 9) and T3 (tag 10): not in the calibration set |
| T-A1-64 (U) | skip: the set already holds P-PWR-2 (needs a radio before it; 0094 changes this on tb/proposed) |
| T-A1-96 (U, L) | a set holding S2 and T3: needs 0094 and 0095 (judged on tb/proposed) |

## 4. The PA's time course: ramps, envelopes, settling

The model's PA is linear and instant. pa.observe gives the settled 100 ms window, rf.log the on and off edges, and
duc.fifo counts samples but not their values.

| Test | Part |
|---|---|
| T-B10-34 | the element's trailing ramp at the PTT release |
| T-B10-06 | the AM carrier and PEP settling "within 200 ms" |
| T-A3-02 | forward power still over the bound 200 ms after REDUCE: the model's REDUCE always brings the PA inside it |
| T-B10-32 | the DUC gets zero samples while the FIFO is empty |
| T-A3-57 | zero samples during an underflow shorter than the underrun time |

## 5. The controller (ctrl.set)

| Test | Part |
|---|---|
| T-A3-10 | a controller ANT or ATU press: not modelled |

T-A1-58 (t_installer) also names "no step waits for, or sends anything to, the controller" as not judged with
ctrl.set; it runs only with --f1 open (group 11).

## 6. The RF-path relay register and the Alex words

| Test | Part |
|---|---|
| T-A3-10 | a register write that switches an RF-path relay: the antenna is read-only until P-ANT-1, and the ATU network is not addressable, so no such register exists yet |

The Alex 0/1 words (High Priority bytes 1428-1435) leave no part: they are ignored by spec ruling ef61499.
T-A3-49, T-A3-55 and T-A3-10 judge "no effect" on the model.

## 7. Level 2 (TCI, part C; after G6)

| Test | Part |
|---|---|
| T-A1-25 | 50 while armed or keyed on level 2 with no P2 session |
| T-A1-38 | SWITCH_LEVEL to an existing level while keyed (level 2 gives 56 before G6) |
| T-A3-36 | the same bounds on TCI (G7250_LIMIT) |
| T-B5-16 | the session end by a level change (SWITCH_LEVEL 2 gets 56 before G6) |

## 8. A second bench host or address (net.hosts)

| Test | Part |
|---|---|
| T-B10-21 | DUC I&Q from another IP address (another port is judged) |
| T-B10-30 | a tune cycle ended by a takeover |
| T-B3-32 (U, L) | skip: a host outside the subnet |
| T-B11-12 | skip: a host outside the subnet (net.outside; judged on the emulator) |

## 9. Emulator-only fixtures (flash, power, pins, Ethernet, broadcast)

The model offers none of these fixtures. Each row is judged on the emulator.

| Fixture | Tests |
|---|---|
| flash.log | T-A1-77, T-A1-86, T-A1-92 (skips) |
| flash.fault | T-A1-85 (skip) |
| flash.timing | T-A1-94 (skip) |
| power.cut | T-A1-83 (skip) |
| gpio.force | T-A3-61 (skip) |
| cpu.fault | T-A3-62 (the unexpected stop itself; part skip) |
| flash ECC (double error in the live C-3 record) | T-A1-87 (part) |
| the stretched compaction | T-A1-15 (part; flash.delay stands for it on the model) |
| sock.log and hw.trace (the address after RF gone) | T-A1-30 (part) |
| hw.trace with PE0-PE10 | T-B6-L01 (skip) |
| hw.trace pa_dac (0088, proposed) | T-B10-13 (part) |
| eth.log | T-A1-70, T-A1-72, T-A1-73 (skips) |
| supply.sim | T-A3-59 (skip) |
| net.broadcast (limited, directed) | T-B3-01, T-B3-03 (skips) |
| net.endpoint | T-A1-101, T-B3-25, T-B3-29, T-B3-34 (skips) |
| fixed source ports 1024 and 7250 | T-B3-33, T-B8-19 (skips: the runner maps no such port) |

## 10. DHCP (dhcp.server)

| Test | Part |
|---|---|
| T-A1-66, T-A1-69, T-A1-74, T-A1-76, T-A1-100 | skip |
| T-A1-98 | a DHCP renewal with the same address (part skip) |
| T-B5-23 | a DHCP renewal during the bursts: not placed yet |

## 11. A model started with other options

These are judged on a model of their own, not on the default instances.

| Option | Tests |
|---|---|
| `--f1 open` (the F1 gate, P-SYS-5) | T-A1-54, -55, -58, -60, -62 (skips); T-A1-59 (the foreign half), T-A1-61 and T-A1-99 (parts) |
| `--relays settle` | T-A3-54 |
| `--t-rf-off-ms 200` | T-A1-29 (its t_rf_off branch is judged best there) |
| `--tx locked` | T-B10-10's 14-before-3 half, T-B4-18, T-B10-01's second case |
| `--tx unlocked` | T-B10-10's 3, 4 and EER half; T-A3-38, T-A3-51, T-B10-16 on a locked model |

## 12. Model behaviour that is not modelled

| Test | Part |
|---|---|
| T-A1-29 | P-RF-3's threshold mode: a forward power held above P_rf_off (1 W) after the unkey is also above the "RF while not keyed" threshold (500 mW) and faults |
| T-A3-56 | a PTT refused at the bound with RF held past it: not built (sensor.set while a PTT waits) |
| T-B10-04 | a PTT packet that crosses the arm confirmation: the model handles its sockets in order |
| T-A1-40 | both outcomes of the arm/UPDATE_BEGIN race in 1000 repetitions: 40 run; the model's fixed socket order makes the arm win almost always |
| T-A1-90 (U, L) | both slots changed: the safe state without network is not modelled |
| T-A3-01 | row 13 FAULT (a TX path found not blocked, A3.7): no way to cause it on the model |
| T-B5-17 | CW select read cleared after the restart: no register reads DUC-specific byte 5 bit [1] back |

## 13. Radio only (hardware values and drills)

| Test | Part |
|---|---|
| T-A3-60 (L) | the fault entry counter over RESTART and a processor watchdog reset: needs P-SYS-9 |
| T-B6-28 | the drill of Annex P's P-RX-2 route (test build, generator, dummy loads) |
| T-B11-09 | an ICMP port unreachable logged and not ending the session: no fixture makes or observes ICMP |
| T-B11-13 | the radio's 8 ms and 12 ms cases of the B11.6a vector (the model's are judged on rf.log's ptt_edge) |

## 14. Parts of a test's own scope

These are not model gaps: the part is judged in another test, or the case cannot occur.

| Test | Part |
|---|---|
| T-A1-27 | ROLLBACK accepted unarmed: not sent (the update tests judge it) |
| T-A3-01 | row 9 SESSION_CHANGED: judged by T-A1-30 and T-B3-25 |
| T-B10-13 | SEND released at a fault entry: judged with the faults of A3.5 |
| T-B10-36 | the change of byte 5 bit [7] or [1] judged while still keyed |
| T-A3-30 | the deferred TX-side fields are ignored on the G7250 |
| T-B5-12 | the STREAM_STATUS reason on a slow link: pending proposed decision 0110 (8 under it, judged on tb/proposed with --proposed 0110; 9 by today's order) |
| T-A1-03 (U, L) | skip: the first-secret window is not open in a run where an earlier test set the secret |

## 15. The emulator counterparts' keyed halves (T-A3-69 to -77, T-B10-49 to -53; M4)

The emulator counterparts of radio-only tests (spec analysis/coverage-audit-m1-m5.md, section 3) judge now only
the halves where nothing keys: a refused edge, arm or setting, and the TX settings a new session gets. Each half
that asserts SEND or moves a relay or pa_dac is the part "needs the TX path (M4)" on every target, the model too,
until the image keys on the emulator and the bench writes it; a test made only of such halves is a skip.
Every test with a no-SEND half (T-A3-69, -71, -74, T-B10-49, -52) also has the part "the positive control" (M4):
the same sequence with the refused condition removed must key, so a refusal is told from a radio that never keys.
While TX is locked the no-SEND results are labelled lock evidence ("no SEND: TX locked"), not the rule (fw review).

| Test | Part |
|---|---|
| T-A3-69 | under a valid arm: no SEND before the confirmation or outside the ranges, SEND on the allowed request |
| T-A3-70 (U, L) | skip: the band relays following DDC0, their switch and settle before SEND |
| T-A3-71 | the drive DAC code at each key within the limit in force |
| T-A3-72, -53 (U, L) | skip: the fold-back cap, and REDUCE then UNKEY, from a sensor word while keyed |
| T-A3-74 | the new owner's PTT edge keys once PA enable is set again |
| T-A3-75, -76 (U, L) | skip: SEND before the relays on a keyed retune; the relay sequence over 1000 retunes |
| T-A3-77 | keyed: another TX_MODE_CLASS releases SEND with reason 10 |
| T-B10-49 | the positive control (the sequence without the refused condition keys) |
| T-B10-50, -51 (U, L) | skip: SEND released at KEYED_TIMEOUT and after the underrun; T/R and SEND following key.log |
| T-B10-52 (L) | the rate and bits reasons 3 and 4 themselves: TX locked gives 14 first (as T-B10-10) |
| T-B10-53 (U, L) | skip: PA enable cleared while keyed releases SEND (reason 7) |

## Follow-ups

- **closed** T-A3-53: the part is a check since the follow-up commits (the model forms CWX elements with break-in clear,
  66a6bfb).
- **closed** T-B11-04: the test counts the 1029 arrivals from drop_1029 and duc.fifo (follow-up commits).
- **closed** T-B5-23: GET_STATS has hp_gap_max_us since ebe0081 (the longest stretch between two reads of port 1027).
- **added** the parts and skips of the 19 emulator and host bodies (4d69a21 to dfc96d7): T-B5-12, -16, -17, T-B11-05,
  -09, -12 and -13 above.
