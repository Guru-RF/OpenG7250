# Decision sheet: 0084–0111 (for ON8ST)

- Status: analysis, 2026-12-01. Changes nothing normative and no decision's status; each
  decision stays proposed until ON8ST answers it.
- Inputs: decisions 0084–0111 at spec/draft 341d9dd; the dry-run branch `applied/all` c15f747
  (every decision with an apply script, at its proposed default: 0 lint findings, 571 test ids);
  the `tb/proposed` log (commits that carry each decision's test body or model change).
- How to answer: per number, "a", "b" or a change. "Rec." is the proposed default of the
  decision file. "Tests" are the test ids in `applied/all` that the decision adds or rewrites.
  "Trial" is the latest `tb/proposed` commit naming the decision. A result is shown only where
  tb reported one to this session; the counted `--proposed` results are not reported yet.

| No. | Question (yes = rec.) | What it changes | Rec. | Tests | Trial |
|-----|-----------------------|-----------------|------|-------|-------|
| 0084 | A band at 0 W counts as outside the transmit ranges? | No key on it; a retune into it unkeys (reason 4, `LIMIT_TX_FREQ`). A1.6 C-6, A3.1a, Table A3-2 | a | T-A3-63; T-A1-28, -87, T-A3-16, T-B8-16, T-B10-12 | 50edc84 |
| 0085 | Drive capped from P-PWR-1 at every key, before RF? | A3.4 rule 4; the closed loop stays the backstop | a | T-A3-64 | 68497f4 |
| 0086 | The drive level sets the power of every TX source (PTT I&Q, CWX, KEY)? | B10.8, A3.4c | a | T-B10-48 | 488eb74 |
| 0087 | 50 MHz AM field = 25 W, or P50 / 4 if lower? | Table P-1 P-PWR-2, B4.8 `tx_band` | a | none | none |
| 0088 | The arm opens no pin; only the key sequence opens the TX path? | A3.6b, A3.9a item 4, B10.9 | a | T-A3-21, -61, T-B10-13 | 831d4b3 |
| 0089 | No separate start-up self-test; start faults take the code of their check, 18 reserved? | A3.5, Table B8-3 | a | T-A3-65 | a8ac714 |
| 0090 | Once `tx` bit 4 = 1: missing and out of range at every read, stuck only where a change is expected? | Table A3-2, P-SEN-2 | a | T-A3-66 | a8ac714 |
| 0091 | Under-voltage below the `UNKEY` value holds the inhibit while unkeyed? | Table A3-2, `LIMIT_INHIBIT` | a | T-B8-14 | 82d389e |
| 0092 | M3 closes by your decision on the listed evidence? | Design note §6; `analysis/m3-evidence.md` | a | process | none |
| 0093 | The first key on the radio waits for P-SYS-1 or a decided mitigation? | Annex P P-SYS-1, design note §6 | a | process | none |
| 0094 | Each value marked unit or board; board values fixed in spec and build? | Annex P, A1.12, A3.4, A1.6 C-3 | **b** | T-A1-64, -87, -96, T-A3-03 | ae2f360 |
| 0095 | P-SEN-1 and P-PWR-2 encodings fixed now (with point 6, `SENSOR_VALID`)? | Annex P, Table M-5, record 0x1F | a | T-A1-102 | 337816a; point 6: 9 of 9 pass (tb) |
| 0096 | P-SEN-5 left out of the freeze rule? | Annex P, A1.12 | a | none | none |
| 0097 | Safety core and host use the same P-SEN-1 constants? | B9.3, P-SEN-1 | a | none | 93c84d5 |
| 0098 | `GET_SENSORS_RAW` 0x0063 added? | Table A1-2, Table M-1, B9.5 | a | T-A1-103 | a8e3626 |
| 0099 | `ANT_SELECT` 0x0501 added? | Table B8-2, B8.3, B4.8, P-ANT-1 | a | T-B8-22 | a48c41f |
| 0100 | `ATU_MODE` 0x0402 added? | Table B8-2, A3.9, A3.9b, P-ATU-1 | a | T-B8-23 | a48c41f |
| 0101 | Byte 1443 to the nearest P-RF-4 step, with `RX_PREAMP` and `FRONTEND_STATE`? | Table B7-2, B8-1 group 6, B8-2 | a | T-B8-24 | 159d9ff |
| 0102 | P-SEN-6 (PA temperature and current conversion) added, in the freeze rule? | Annex P, B8-1 group 3, A3-2 | a | T-B9-07 | a8e3626 |
| 0103 | ATU tuned states in RAM only, per `tx_band` entry and antenna? | A3.9b, A3.6, P-ATU-1 | a | T-A3-67 | a48c41f |
| 0104 | Each build ships a store map; each compaction logged with its cause? | A1.6, A1.7 | a | T-A1-86, -92 | 3e6c5e5 |
| 0105 | Keyed calibration steps only in a measurement build (`SET_MEASUREMENT_FLAG` 0x0070)? | Annex P, A1.12, B10.2, Table A1-2 | a | T-A1-104 | 4428a95 |
| 0106 | Table P-4 encodings fixed now; the rest wait for the HIS? | Annex P, Table M-5 | a | T-A1-105 | 337816a |
| 0107 | WARN hysteresis, inhibits kept at a reset, when a trip counts? | Table A3-2, A3.5, `TRIP_COUNT` | a | T-A3-68, T-B8-13 | 82d389e |
| 0108 | A stop packet stops and changes nothing else? | B5.4, Table B7-2 | a | T-B5-24 | 951e773 |
| 0109 | M4 closes by your decision on the listed evidence? | Design note §6; `analysis/m4-evidence.md` | a | process | none |
| 0110 | Stream reason order 10, 8, 9 (slow link reads 8)? | Table B8-3, B5.8 | a | T-B5-12 | cf2983c |
| 0111 | While link-local, every source is inside the subnet? | B11.15, A1.10, A1.6 C-7 | a | T-A1-12, T-B11-12 | none yet |

Dependencies to keep in mind when answering:
- 0094 is the one decision whose default is (b). With (b), 0095's P-PWR-2 encoding is used by
  the build and the reference model, not by `SET_CALIBRATION`. Its Kind values for P-RF-1,
  P-RF-4, P-RF-5 and P-ANT-1 ("board") still need your confirmation.
- 0102 extends 0095 point 6: `SENSOR_VALID` bits 2, 5 and 7 become valid only with P-SEN-6.
- 0092 and 0109 have no apply script; they name what closes M3 and M4. 0093 gates 0109 item 2.
- 0087, 0093, 0096 and 0097 add no test. They change an Annex P row or a rule that is checked
  through other tests.
