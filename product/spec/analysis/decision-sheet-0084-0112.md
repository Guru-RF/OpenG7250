# Decision sheet: 0084–0112 (for ON8ST)

> **Update 2026-12-05:** ON8ST accepted every proposed decision 0084–0115 as the answer sheet
> recommends (spec/draft bc0335a; (a) throughout, except 0094 (b), 0113 (c), 0114 (b), 0115 (a)),
> and the 14 emulator tests are numbered (T-A3-E01..E09 → T-A3-69..77, T-B10-E01..E05 →
> T-B10-49..53). Where this file calls those decisions or tests "proposed", they are now accepted
> and in force; the proposed Annex P encodings are in Table P-1.

- Status: analysis, 2026-12-01; updated the same day for the amendments since 4c6e54a (section
  "Amendments since the first sheet"). Changes nothing normative and no decision's status;
  each decision stays proposed until ON8ST answers it.
- Inputs: decisions 0084–0112 at spec/draft 996a51c; the dry-run branch `applied/all` 1757b02
  (every decision with an apply script, at its proposed default: 0 lint findings, 572 test ids);
  the `tb/proposed` log (commits that carry each decision's test body or model change).
- How to answer: per number, "a", "b" or a change. "Rec." is the proposed default of the
  decision file. "Tests" are the test ids in `applied/all` that the decision adds or rewrites.
  "Trial" is the latest `tb/proposed` commit naming the decision. The verdicts of the third,
  uncounted trial are in section "Third trial" below.

| No. | Question (yes = rec.) | What it changes | Rec. | Tests | Trial |
|-----|-----------------------|-----------------|------|-------|-------|
| 0084 | A band at 0 W counts as outside the transmit ranges? | No key on it; a retune into it unkeys (reason 4, `LIMIT_TX_FREQ`). A1.6 C-6, A3.1a, Table A3-2 | a | T-A3-63; T-A1-28, -87, T-A3-16, T-B8-16, T-B10-12 | 50edc84 |
| 0085 | Drive capped from P-PWR-1 at every key, before RF? | A3.4 rule 4; the closed loop stays the backstop | a | T-A3-64 | 68497f4 |
| 0086 | The drive level sets the power of every TX source (PTT I&Q, CWX, KEY), and `REDUCE` lowers that drive (amended)? | B10.8, A3.4c | a | T-B10-48 | 488eb74 |
| 0087 | 50 MHz AM field = 25 W, or P50 / 4 if lower? | Table P-1 P-PWR-2, B4.8 `tx_band` | a | none | none |
| 0088 | The arm opens no pin; only the key sequence opens the TX path? | A3.6b, A3.9a item 4, B10.9 | a | T-A3-21, -61, T-B10-13 | 831d4b3 |
| 0089 | No separate start-up self-test; start faults take the code of their check, 18 reserved? | A3.5, Table B8-3 | a | T-A3-65 | a8ac714 |
| 0090 | Once `tx` bit 4 = 1: missing and out of range at every read, stuck only where a change is expected? | Table A3-2, P-SEN-2 | a | T-A3-66 | a8ac714 |
| 0091 | Under-voltage below the `UNKEY` value holds the inhibit while unkeyed? | Table A3-2, `LIMIT_INHIBIT` | a | T-B8-14 | 82d389e |
| 0092 | M3 closes by your decision on the listed evidence? | Design note §6; `analysis/m3-evidence.md` | a | process | none |
| 0093 | The first key on the radio waits for P-SYS-1 or a decided mitigation? | Annex P P-SYS-1, design note §6 | a | process | none |
| 0094 | Each value marked unit or board; board values fixed in spec and build? | Annex P, A1.12, A3.4, A1.6 C-3 | **b** | T-A1-64, -87, -96, T-A3-03 | ae2f360 |
| 0095 | P-SEN-1 and P-PWR-2 encodings fixed now (with point 6, `SENSOR_VALID` and the per-band sets; amended)? | Annex P, Table M-5, record 0x1F, B9.3 | a | T-A1-102 | 337816a; point 6: 9 of 9 pass (tb) |
| 0096 | P-SEN-5 left out of the freeze rule? | Annex P, A1.12 | a | none | none |
| 0097 | Safety core and host use the same P-SEN-1 constants? | B9.3, P-SEN-1 | a | none | 93c84d5 |
| 0098 | `GET_SENSORS_RAW` 0x0063 added (one PA temperature entry; amended)? | Table A1-2, Table M-1, B9.5 | a | T-A1-103 | a8e3626 |
| 0099 | `ANT_SELECT` 0x0501 added? | Table B8-2, B8.3, B4.8, P-ANT-1 | a | T-B8-22 | a48c41f |
| 0100 | `ATU_MODE` 0x0402 added? | Table B8-2, A3.9, A3.9b, P-ATU-1 | a | T-B8-23 | a48c41f |
| 0101 | Byte 1443 to the nearest P-RF-4 step, with `RX_PREAMP` and `FRONTEND_STATE`? | Table B7-2, B8-1 group 6, B8-2 | a | T-B8-24 | 159d9ff |
| 0102 | P-SEN-6 (PA temperature and current conversion) added, in the freeze rule? | Annex P, B8-1 group 3, A3-2 | a | T-B9-07 | a8e3626 |
| 0103 | ATU tuned states in RAM only, per `tx_band` entry and antenna? | A3.9b, A3.6, P-ATU-1 | a | T-A3-67 | a48c41f |
| 0104 | Each build ships a store map; each compaction logged with its cause; `(forced)` in test builds only (amended)? | A1.6, A1.7 | a | T-A1-86, -92 | 3e6c5e5 |
| 0105 | Keyed calibration steps only in a measurement build (`SET_MEASUREMENT_FLAG` 0x0070)? | Annex P, A1.12, B10.2, Table A1-2 | a | T-A1-104 | 4428a95 |
| 0106 | Table P-4 encodings fixed now; the rest wait for the HIS? | Annex P, Table M-5 | a | T-A1-105 | 337816a |
| 0107 | WARN hysteresis, inhibits kept at a reset, when a trip counts? | Table A3-2, A3.5, `TRIP_COUNT` | a | T-A3-68, T-B8-13 | 82d389e |
| 0108 | A stop packet stops and changes nothing else? | B5.4, Table B7-2 | a | T-B5-24 | 951e773 |
| 0109 | M4 closes by your decision on the listed evidence? | Design note §6; `analysis/m4-evidence.md` | a | process | none |
| 0110 | Stream reason order 10, 8, 9 (slow link reads 8)? | Table B8-3, B5.8 | a | T-B5-12 | cf2983c |
| 0111 | While link-local, every source is inside the subnet? | B11.15, A1.10, A1.6 C-7 | a | T-A1-12, T-B11-12 | none yet |
| 0112 | A measurement build takes its bias while keyed from P-PWR-5 in the stored set, also when the set is incomplete? | Annex P "Measurement build" (0105) | a | T-A1-106 | none yet |

Dependencies to keep in mind when answering:
- 0094 is the one decision whose default is (b). With (b), 0095's P-PWR-2 encoding is used by
  the build and the reference model, not by `SET_CALIBRATION`. Its Kind values for P-RF-1,
  P-RF-4, P-RF-5 and P-ANT-1 ("board") still need your confirmation.
- 0102 extends 0095 point 6: `SENSOR_VALID` bits 2, 5 and 7 become valid only with P-SEN-6.
- 0112 needs 0105: it adds a sentence to 0105's paragraph "Measurement build". Under 0105 (b)
  it falls away.
- 0092 and 0109 have no apply script; they name what closes M3 and M4. 0093 gates 0109 item 2.
- 0087, 0093, 0096 and 0097 add no test. They change an Annex P row or a rule that is checked
  through other tests.

## Amendments since the first sheet (4c6e54a)

Each was made before acceptance, and each decision file says so in its question line.

| No. | What changed | Why | Commit |
|-----|--------------|-----|--------|
| 0086 | Point 4 added. `REDUCE` lowers the drive in force for whichever source is keyed: PTT with DUC I&Q, CWX or KEY. It lowers until the value is inside the limit for forward power and supply, and caps at the drive that maps to `P_swr` or `P_temp` for SWR and temperature. The drive in force is the lower of byte 345 (never changed by the radio) and the reduced drive. A reduction holds over a change of source within one transmission. The test adds a `REDUCE` during CWX | fw's review of prep/all2 found the code without it: "lowers that same path" did not say what is lowered, for which source, or how it combines with the host's drive. That a reduction holds over a change of source is this session's choice, for you to confirm | 996a51c |
| 0095 | Point 6 gains "per band". With *n* > 1 sets, the firmware and the safety core convert with set *i* of the `tx_band` entry holding DUC0, as B9.3 has the host do. Outside every entry (unkeyed only), they use the set that gives the highest power. Validity does not depend on the band. The apply script adds this to B9.3 | Same review: point 6 did not say which set the firmware uses. The highest-power set outside every entry keeps the "RF while not keyed" check conservative; it is this session's choice, for you to confirm | 996a51c |
| 0098 | Item 2: the reply holds PA temperature index 0 only. The test expects one entry per sensor that record `telemetry` reports, with none for PA temperature 1–3 or for supply current | fw (F7): the record and the hardware have one PA temperature input (ADC1, [HIS] HIS 85), and 0098 item 3 already lists only the sensors the hardware has, but the first test expected indices 0–3. The record was right; the test changed | e690e00 |
| 0104 | Item 4 added. Every build, release included, logs the first five compaction causes. Only a test build can force a compaction, by a trigger of its own outside the network interface, which fw names beside the store map. A release has no such path and never logs `(forced)` | Same review: "a release build never logs it" did not say how a release keeps that true, or which causes every build logs | 996a51c |
| 0112 | New since the first sheet. A measurement build takes its bias while keyed from P-PWR-5 in the stored calibration set, also when the set is incomplete; with none it is 0. The operator steps the bias with `SET_CALIBRATION` between sessions | `analysis/measurement-protocols.md` O1: 0105 did not say where a measurement build's bias comes from, and with the bias at 0 the PA gives no output, so no keyed calibration step could run | 4c755ff |

Also for your answer, from `analysis/measurement-protocols.md` (analysis, not decisions):
- **O5, bench choices of the protocols**, none taken from a source: the margins (0.3 V, 5 °C, 10 %,
  6 dB); *c2* = 50.0 as the convention for the power constants; −43 dBc as the second-harmonic
  level for the 50 MHz maximum; the fit tolerances (5 %, and 10 % for reverse power); and the
  under-voltage sweep below the supply range (to 11.0 V, never above the rating). They were
  written so that the protocols can run; change any of them and the protocols follow.
- **O6, P-SEN-5's sets** (an amendment to 0106). Table P-4 gives P-SEN-5 "per set", which there
  means one set per `tx_band` entry and does not fit a receive level. ctl proposes sets by receive
  frequency range, `{start_hz, stop_hz, level_fs_cdbm}`, and uses that form provisionally. If you
  agree, 0106 is amended to say so.

## Third trial (uncounted), per decision

The verdicts emu sent on 2026-12-01: an **uncounted** trial of the proposed decisions. Image fw-m2
prep/all2 26a19e0. From fw-m2's branch list, as openg7250 gives it (the first report's "0084–0108
without 0105" was too broad), it held 0084, 0085, 0086, 0088, 0089, 0091, 0095, 0098, 0099, 0100,
0101, 0102, 0103, 0104, 0107 and 0108. It had no prep branch for 0087, 0090, 0092, 0093, 0094, 0096,
0097, 0106, 0109, 0110 or 0111 (several of those are spec-only); 0105 and 0112 are kept apart. A
decision not in the image has no evidence from this trial, whatever its tests show. Bench
tb/proposed 09476f4, emulator bb33b50 with `emulator.proposed`, run 18:36–20:03. Totals over the
whole run as reported: pass 146, fail 3, skip 58, blocked 18, error 0, of 225. One of the three
fails, T-A1-96, is since corrected to "not judged" (below).

- skip: the bench cannot judge the test on this target (on the emulator, mostly a key or a
  fixture it lacks);
- blocked: the test waits for a measurement on the radio;
- not run: the test is not among the 225, being a needs-radio target or not on this image.

| No. | Tests and their verdicts |
|-----|--------------------------|
| 0084 | T-A3-63 skip; T-A1-28 blocked; T-A1-87 pass; T-A3-16, T-B8-16, T-B10-12 not run |
| 0085 | T-A3-64 skip |
| 0086 | T-B10-48 skip |
| 0088 | T-A3-61 pass; T-A3-21, T-B10-13 not run |
| 0089 | T-A3-65 skip |
| 0090 | T-A3-66 skip (0090 not in the image: not evidence) |
| 0091 | T-B8-14 not run |
| 0094 | not evidence for 0094: the image had no 0094 code. T-A1-87 pass (it counts for 0084), T-A3-03 pass, T-A1-64 skip, T-A1-96 not judged (below) |
| 0095 | T-A1-102 pass |
| 0098, 0099, 0100, 0101, 0102, 0103 | T-A1-103, T-B8-22, T-B8-23, T-B8-24, T-B9-07, T-A3-67: each skip |
| 0106 | T-A1-105 skip (0106 not in the image: not evidence) |
| 0104 | T-A1-86 skip; T-A1-92 skip |
| 0105 | T-A1-104 skip (0105 kept apart, not in the image: not evidence) |
| 0107 | T-A3-68 skip; T-B8-13 not run |
| 0108 | T-B5-24 skip |
| 0110 | T-B5-12 **fail** (0110 not in the image: not evidence) |
| 0111 | T-B11-12 **fail**; T-A1-12 not run (0111 not in the image: not evidence) |
| 0112 | T-A1-106 not run (0112 kept apart, not in the image) |
| 0087, 0092, 0093, 0096, 0097, 0109 | no test (process decisions, or checked through other tests) |

The fails, as emu reports them. emu's totals count T-A1-96 among them; emu and openg7250 have
since corrected it:
- **T-A1-96**: not judged (wrong build_pwr2: an endpoint set-up error, not an image or
  decision-text finding). It will be rerun with build_pwr2 false.
- **T-B11-12** is fixed in fw/v2 2626c4f, which this image does not hold. Its link-local case is
  0111's, and 0111 was not in the image.
- **T-B5-12** is a timing test, judged only in a counted run's quiet part. Its reason value is 0110's,
  and 0110 was not in the image.

So no fail points at a proposed decision's text. The many skips say that most of the decisions' own
tests cannot yet be judged on the emulator: they need the TX path (M4) or a fixture
(`analysis/coverage-audit-m1-m5.md` O1). Where a decision in the image had a test that ran, it passed: T-A1-87 (0084), T-A1-102 (0095) and
T-A3-61 (0088). T-A3-03 passed too, but under 0094, which the image did not hold. This trial counts for nothing; the counted run of item 3 is still to come.

## Fourth trial (uncounted), per decision

The verdicts emu sent on 2026-12-02: an **uncounted** trial of the proposed decisions.
- Image fw-m2 prep/all2 8f7644b on fw/v2 189be1f. As openg7250 gives it, it held 0084–0086,
  0088–0091, 0095, 0098–0104, 0106–0108, 0110 and 0111. Not 0087, 0092–0094, 0096, 0097, 0105,
  0109 or 0112–0115.
- Bench tb/proposed 77fd204; emulator 96a1f2b with `emulator.proposed` (26 ids: 0084–0093 without
  0094, 0095–0104, 0106–0111) and build_pwr2 false (the set-up error of the third trial corrected).
- Run 14:43–16:07.
- Totals: pass 149, **fail 0**, skip 71, blocked 18, error 1 (T-B10-L11, an emulator runner
  fault, "not a verdict on the image"), of 239.

A decision not in the image has no evidence from this trial, whatever its tests show. The same
words as in the third trial: skip, blocked, not run.

| No. | Tests and their verdicts |
|-----|--------------------------|
| 0084 | T-A1-87 **pass**; T-A1-28 blocked; T-A3-63 skip; T-A3-16, T-B8-16, T-B10-12 not run |
| 0085, 0086, 0089 | T-A3-64, T-B10-48, T-A3-65: each skip |
| 0088 | T-A3-61 **pass**; T-A3-21, T-B10-13 not run |
| 0090 | T-A3-66 skip |
| 0091 | T-B8-14 not run |
| 0094 | not in the image: not evidence. T-A1-64 pass and T-A3-03 pass run as today's text; T-A1-96 skip |
| 0095 | T-A1-102 **pass** |
| 0098, 0099, 0100, 0101, 0102 | T-A1-103, T-B8-22, T-B8-23, T-B8-24, T-B9-07: each skip |
| 0103 | T-A3-67 skip; T-A3-25 not run |
| 0104 | T-A1-86 skip; T-A1-92 skip |
| 0105, 0112 | not in the image: T-A1-104 skip; T-A1-106 not run |
| 0106 | T-A1-105 skip |
| 0107 | T-A3-68 skip; T-B8-13 not run |
| 0108 | T-B5-24 skip |
| 0110 | T-B5-12 **pass** |
| 0111 | T-B11-12 **pass**; T-A1-12 not run |
| The 14 proposed emulator tests | T-A3-E01 to -E09 and T-B10-E01 to -E05: each skip (they need the TX path, M4) |

What the fourth trial shows:
- **No fail**, the first trial without one.
- The decisions in the image with a test that ran passed it: 0084 (T-A1-87), 0088 (T-A3-61), 0095
  (T-A1-102), 0110 (T-B5-12) and 0111 (T-B11-12). The third trial's two fails under 0110 and 0111
  are passes now: the image holds both decisions, and fw/v2 has the B11.15 fix.
- Most decisions' own tests still cannot be judged on the emulator: they need the TX path (M4) or
  a fixture (`analysis/coverage-audit-m1-m5.md` O1). For them the trial shows only that nothing
  else broke.
- It counts for nothing; the counted run is 85a2c31's (`analysis/m3-evidence.md`,
  `analysis/m4-evidence.md`).
