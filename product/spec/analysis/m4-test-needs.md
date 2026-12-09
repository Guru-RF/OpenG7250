# M4 from the spec's side: what each T-B10 test needs before it can pass

> **Update 2026-12-06:** brought up to 0122 (P-ATU-1 a board value) and 0123 (RF-path values of a
> measurement build), with a new section 6 on the measurement-build route; then to 0124 (DUC I&Q
> under the flag, provisional P-TIM-2) and 0125 (`RF_PATH_TEST`, which lets protocol 0.7 run).

- Status: analysis, 2026-12-05 (PLAN 24). Changes nothing normative. For every M4 test id (the 53
  T-B10 rows of Annex X3), what must exist before it can pass on the emulator, and then on the
  radio: the firmware's TX path, a fixture, a measured Annex P value, or a HIS radio check.
- Sources: the spec at spec/draft c5b8d89 (B10, A3.9a, A3.9b, A1.12, Annex P freeze rule, Table
  P-1, Annex X3); decisions 0036, 0085, 0086, 0088, 0093, 0105, 0109, 0112, 0115, 0116, 0119, 0120, 0122–0125;
  `analysis/m4-evidence.md` (targets, model results, gaps); `analysis/m4-firmware-tx-path.md`;
  `analysis/measurement-protocols.md`; `analysis/his-questions-transmit-2026-11-30.md` (HIS 85
  radio checks); fw's `docs/m4-plan.md` section 0 (fw/v2-m1 e130d74), section 5.

## 1. The gates every keyed test shares

**On the emulator** (E-gates):
- **E-TX, the TX path built** (0115 (a); `analysis/m4-firmware-tx-path.md`): the run-time TX path
  that reads the stored set and sets `tx` bit 4 (A1.12 item 3), the A3.9a key sequence (T/R and RX
  attenuator, relay settle, SEND, RF delay, RF; RF gone before any relay at the unkey, bounded by
  `t_rf_off` + `t_settle`, 0116), the drive cap at the key (0085) on one drive path (0086), and the
  arm that opens nothing (0088). r1.0 as built has none of it: every arm gets `NOT_CALIBRATED`.
- **E-SET, a complete simulated set**: `tx` bit 4 = 1 needs every unit value of the freeze rule
  held by the stored set (P-RX-2, P-SEN-1, P-SEN-3, P-SEN-6, P-PWR-1, P-PWR-5, P-RF-2). Since 0122,
  P-ATU-1 is a board value (E-BUILD), so every unit value of the rule has an encoding and a
  simulated set can be complete. (Before 0122, P-ATU-1 had no encoding and no set could hold it.)
  Short of a complete set, a measurement build arms with its flag set (section 6).
- **E-BUILD, the board values in the build** (0094 (b); A1.12 item 3): `tx` bit 4 also needs every
  board value of the freeze rule held by the build (P-RF-1, P-RF-3 to -5, P-ANT-1, P-ATU-1 since
  0122, P-SEN-2, P-SEN-4, P-PWR-2 to -4, P-TIM). fw/v2-m1 holds none (`freeze::BUILD_HOLDS` empty, section 5), so an
  emulator run needs a test build with simulated board values, besides the stored set: the
  emulator keying build of 0129 (accepted 2026-12-09; Annex P "Emulator keying build").
- **E-PINS, the HIS pin facts** (fw's `safety::keyseq` refuses to key until they are complete,
  section 5): which T/R line is SEND; the chain B front-end TX bits; the transmit enable's bits in
  configuration byte 0; whether PA10 drops all of chain A (`analysis/his-questions-transmit-2026-11-30.md`
  question 3). All open in HIS 85 and HIS 80, each with a radio check, so they block the emulator
  too unless the emulator run uses simulated facts, as the 0129 build does.
- **E-GO, ON8ST's go for keying**: fw keeps an assert that `BoardRf::key` keys nothing until ON8ST's
  go for keying on a radio, its removal its own reviewed commit (section 5). An emulator run of the
  keyed tests needs that removal, or an emulator-only build without it: the 0129 build, which
  keys only with the emulator's identity present, checked in the key path.
- **Fixtures** named per test below: `key.log`, `hw.observe`, `hw.trace`, `net.hosts`,
  `time.scale`, `duc.fifo` values.

**On the radio** (R-gates), before any keyed test (B10 first paragraph; 0093; 0109):
- drill F1 (P-SYS-5) before the first flash; P-SYS-1 shown or a mitigation decided (0093);
- M3 closed (0092);
- every freeze-rule value held (A1.12 item 3): P-RX-2, P-SEN-1 to -4, P-SEN-6, P-PWR, P-TIM,
  P-RF, P-TX-1, P-ATU-1 (a board value, 0122), P-ANT-1, P-SYS-9; measured by protocols 1 to 6 and the HIS
  radio checks;
- dummy loads on both antenna ports.

## 2. Per test

"E now": passes on the emulator with today's locked image. "E needs": what the emulator run needs
beyond that. "Radio needs": beyond the R-gates. "—" means nothing beyond the gates.

| Test | Subject (shortened) | E now | E needs | Radio needs |
|------|---------------------|-------|---------|-------------|
| T-B10-01 | no arm with `tx` bit 1 = 0 | n/a | not applicable to r1.0 (ON8ST, 2026-12-05) | — |
| T-B10-02 | correct arm confirmed, new generation | no | E-TX, E-SET | — |
| T-B10-03 | each arm precondition rejects with its reason | partly: reasons before `NOT_CALIBRATED` in B10.2's order | E-SET for the reasons after it (`NOT_CALIBRATED` itself is judged locked) | — |
| T-B10-04 | PTT already 1 at confirmation does not key | no | E-TX, E-SET; packets crossing the confirmation (the model cannot reorder) | — |
| T-B10-05 | a stale token does not arm | no | E-SET (the arm path) | — |
| T-B10-06 | `NO_MODE_CLASS`; AM carrier and PEP settle | `NO_MODE_CLASS` half | E-TX, E-SET; a PA model with a time course | P-PWR-2, P-PWR-3; the detector kind (HIS-11) |
| T-B10-07 | no HP packet for the keyed timeout unkeys | no | E-TX, E-SET | — |
| T-B10-08 | `KEYED_TIMEOUT` outside 100–500 refused | yes | — | — |
| T-B10-09 | 5 min continuous TX unkeys | no | E-TX, E-SET; `time.scale` | thermal care at full power (a stricter limit for the test) |
| T-B10-10 | DUC rate or bits refused, reason order | locked half (14 first) | E-SET for the 3, 4 and EER half | — |
| T-B10-11 | DUC underflow unkeys after the underrun time | no | E-TX, E-SET | P-TIM-2 |
| T-B10-12 | no key outside the ranges or at 0 W | no | E-TX, E-SET (a key attempt) | the 50 MHz value of P-PWR-2 for the 0 W case after it is set |
| T-B10-13 | SEND only while keyed; bias and chain A only while keyed | no | E-TX, E-SET; `hw.observe`, `hw.trace` pa_dac | which line is SEND (HIS 85: PC7, PF6 or PH11, HYPOTHESIS); bias settle (HIS 85 radio check) |
| T-B10-14 | `ATU_TUNE` needs the arm; tunes within its limit | no | E-TX, E-SET; E-BUILD with a simulated P-ATU-1 | P-ATU-1 (latch meanings, tune power, HIS-08) |
| T-B10-15 | not in v1.0 (0030) | — | — | — |
| T-B10-16 | `KEYED_TIMEOUT` refusal, reset, unkey at T | refusal and reset halves | E-TX, E-SET for the unkey timing | — |
| T-B10-17 | EER refuses TX IQ, reason 12 | partly (reason 14 first while locked) | E-SET | — |
| T-B10-18 | DUC bytes 0 read as 192 and 24 | yes | — | — |
| T-B10-19 | `TX_MODE_CLASS` 0 and > 4 refused | yes | — | — |
| T-B10-20 | repeated arm keeps the generation | no | E-SET | — |
| T-B10-21 | DUC I&Q from another source discarded | another port judged | E-TX, E-SET; `net.hosts` (another IP address) | — |
| T-B10-22 | `ATU_TUNE` unarmed gets `NOT_ARMED` | no: before P-ATU-1 an unarmed `ATU_TUNE` gets `NOT_CALIBRATED` (T-B10-41) | E-SET; E-BUILD with a simulated P-ATU-1 | P-ATU-1 |
| T-B10-23 | PTT during a tune; timeout ends the tune | no | E-TX, E-SET; E-BUILD with a simulated P-ATU-1 | P-ATU-1 |
| T-B10-24 | underflow in class CW with PTT; none with CWX | no | E-TX, E-SET (CWX half); KEY not in v1.0 | P-TIM-2 |
| T-B10-25 | byte 58 cleared while keyed unkeys | no | E-TX, E-SET | — |
| T-B10-26 | dash held over 1 s unkeys, reason 9 | no | E-TX, E-SET; `key.log` | — |
| T-B10-27 | class change while keyed unkeys first | no | E-TX, E-SET | — |
| T-B10-28 | `ATU_TUNE` during a cycle; 0 aborts | no | E-TX, E-SET; E-BUILD with a simulated P-ATU-1 | P-ATU-1 |
| T-B10-29 | byte 5 bits and the keyer | no | E-TX, E-SET; `key.log` | — |
| T-B10-30 | after a failed, aborted or taken-over tune | no | E-TX, E-SET; E-BUILD with a simulated P-ATU-1; `net.hosts` for the takeover | P-ATU-1 |
| T-B10-31 | `ATU_TUNE` repeated within 2 s | no | E-TX, E-SET; E-BUILD with a simulated P-ATU-1 | P-ATU-1 |
| T-B10-32 | no DUC I&Q at the key: unkey, reason 3 | no | E-TX, E-SET; `duc.fifo` sample values | P-TIM-2, P-RF-2, P-RF-3 |
| T-B10-33 | CWX keyer modes | no | E-TX, E-SET; `key.log` | — |
| T-B10-34 | break-in clear: PTT keys, elements form RF | no | E-TX, E-SET; `hw.observe` (T/R relay, SEND) | the T/R line functions (HIS 85); the trailing ramp (PA time course) |
| T-B10-35 | break-in clear, no PTT: no RF, reported | partly (nothing keys while locked) | E-TX, E-SET for the "keyed" contrast | — |
| T-B10-36 | break-in set: KEY or CWX inside PTT | no | E-TX, E-SET (CWX half) | — |
| T-B10-37 | not in v1.0 (0030) | — | — | — |
| T-B10-38 | EER or rate change while keyed | no | E-TX, E-SET | — |
| T-B10-39 | paddle during the relay settle | no | E-TX, E-SET with P-RF-2 (`t_settle` 20 ms simulated) | P-RF-2 |
| T-B10-40 | PTT held, no element, no underrun unkey | no | E-TX, E-SET | — |
| T-B10-41 | `tx` bit 4 = 0: arm gets `NOT_CALIBRATED` | yes | — | before calibration only (a radio check that needs no RF) |
| T-B10-42 | `tx` bit 4 = 0: DUC I&Q discarded, reason 14 | yes | `hw.observe` | before calibration only (no RF) |
| T-B10-43 | CWX timing at *S* and *W* | no | E-TX, E-SET; `key.log` | — (timing on the air with a scope, optional) |
| T-B10-44 | weight | no | E-TX, E-SET; `key.log` | — |
| T-B10-45 | strict character spacing | no | E-TX, E-SET; `key.log` | — |
| T-B10-46 | iambic modes A and B | no | E-TX, E-SET; `key.log` | — |
| T-B10-47 | tune cycle end reasons 11, states 3 and 4 | no | E-TX, E-SET; E-BUILD with a simulated P-ATU-1 | P-ATU-1 |
| T-B10-48 | CWX at drive 128 and 255 against P-PWR-1 | no | E-TX, E-SET with P-PWR-1; a forward-power fixture | P-PWR-1, P-PWR-5 (protocol 6); P-SEN-1 (protocol 2) |
| T-B10-49 | no mode class: `NO_MODE_CLASS`, no SEND | yes (reason 9 comes before `NOT_CALIBRATED`) | `hw.observe` for SEND | — |
| T-B10-50 | SEND released at the keyed timeout | no | E-TX, E-SET; `hw.observe` | — |
| T-B10-51 | T/R relay and SEND follow `key.log` | no | E-TX, E-SET; `key.log`, `hw.observe` | the T/R line functions (HIS 85) |
| T-B10-52 | DUC rate or bits stop DUC0; reason 14 first while locked | locked half | E-SET for the unlocked half | — |
| T-B10-53 | byte 58 cleared releases SEND | no | E-TX, E-SET; `hw.observe` | — |

## 3. Totals

- In scope: 51 (T-B10-15 and -37 are not in v1.0, 0030); T-B10-01 not applicable: 50 to show.
- Pass on the emulator with the locked image now, wholly: 6 (T-B10-08, -18, -19, -41, -42, -49);
  partly: 8 more (-03, -06, -10, -16, -17, -21, -35, -52). Where a row names `hw.observe`, `hw.trace` or
  `key.log`, the emulator has them (`analysis/m4-evidence.md`); `net.hosts`, `time.scale` and
  `duc.fifo` sample values are bench work.
- Need E-SET (and almost all E-TX) for all or part: the other 44. Every one of them also needs
  E-BUILD, E-PINS and E-GO for its keyed part.
- The seven ATU tests (T-B10-14, -22, -23, -28, -30, -31, -47) need a build that holds P-ATU-1
  (E-BUILD, 0122): a simulated one on the emulator, the confirmed HIS-08 meanings on the radio. A
  measurement build holds no P-ATU-1, so they stay out of the measurement-build route (section 6).
- Need a measured value beyond the R-gates on the radio: P-PWR-2/3 (-06, -12), P-TIM-2 (-11, -24,
  -32), P-RF-2/3 (-32, -39), P-ATU-1 (seven ATU tests), P-PWR-1/5 and P-SEN-1 (-48).
- Need a HIS radio check (HIS 85): which line is SEND (-13), the T/R line functions (-34, -51), the
  bias settle time (-13).

## 4. What follows for the spec

- P-ATU-1's missing encoding, the critical-path item this file first found, is settled: 0122 (b),
  accepted 2026-12-06, makes P-ATU-1 a board value held by the build.
- The measurement-build route could not key, for want of RF-path values: settled by 0123 (a),
  accepted 2026-12-06 (section 6).
- `ATU_TUNE`'s write reject reasons have no stated order in Table B8-2; T-B10-41 implies that
  `NOT_CALIBRATED` comes before `NOT_ARMED` while the ATU values are not set, and T-B10-22 then runs
  only with P-ATU-1. An editorial sentence in the `ATU_TUNE` row would make that order explicit;
  offered, not made here.

## 5. Cross-check with fw's `docs/m4-plan.md` section 0

fw's section 0 (fw/v2-m1 e130d74, unchanged since a44e41b), as fw sent it on 2026-12-05, against
sections 1 to 3:

| fw step | State in fw | What it means for the tests |
|---------|-------------|-----------------------------|
| 1, `tx` bit 4 from the stored set and the build's part of the rule | done; the build holds no part, so bit 4 is 0 | E-SET is necessary but not enough: E-BUILD added to section 1. Matches A1.12 item 3 and 0094 (b) |
| 2, the key order (A3.9a item 4) | rules done; `run_key` refuses unless the pin facts are complete | E-PINS added to section 1: the SEND line, the chain B TX bits, the enable's bits in byte 0, PA10 (my HIS question 3, still HYPOTHESIS in HIS 85). They gate every keyed test on the emulator too, not only on the radio |
| 3, relays and the bounded wait (0116) | host rules done and wired; the board does not call `set_relays` yet (needs P-RF-3 in the build and P-RF-1's receive state); since e130d74, 30d68e5 (T-A3-56), 184154f (T-A3-30), e686972 (A3.9b items 2, 6), in review | T-B10-32 and -39 (relay timing) need P-RF-2/3 and P-RF-1 in the build (E-BUILD); the ATU tests' relay part follows e686972 |
| 4, the drive (0085, 0086) | rules and host tests in; DAC channel 1 waits on step 2 | T-B10-48 needs step 2 (E-PINS) before its drive write, and P-PWR-1 |
| 5, the measurement build (0105, 0112) | done except its emulator half | with the flag set it accepts the arm while `tx` bit 4 stays 0 (B10.2 item 3), under its caps: an early emulator route for the keyed T-B10 tests once E-PINS and E-GO allow keying, but not M4's evidence (0109 asks of the release build) |
| asserts | `BoardRf::key` keys nothing until ON8ST's go; the build holds no part of the rule; the FPGA bus gate closed | E-GO added to section 1; the FPGA bus gate is P-RX-2's (HIS 80 F4-Q1), an R-gate |

Agreement: fw's order of work matches the gates of section 1, and no fw step contradicts a T-B10
row. Two things section 0 adds that this file had not: E-BUILD (board values in a test build) and
E-PINS (the HIS facts gate the emulator run too). One thing this file adds that section 0 does not
name: P-ATU-1's missing encoding, which kept `tx` bit 4 at 0 even with every other value held
(settled by 0122).

## 6. The measurement-build route (0105, 0123)

A measurement build with its flag set accepts the arm while `tx` bit 4 stays 0 (B10.2 item 3), and
since 0123 it keys once the unkeyed RF-path checks of protocol 0.7 are built in; 0125's
`RF_PATH_TEST` is how 0.7 makes its unkeyed writes. Since 0124 the flag counts as `tx` bit 4 for the
owner's DUC I&Q, with a provisional P-TIM-2 (underrun time the `KEYED_TIMEOUT` in force, FIFO 4800
samples). It runs under its
caps: forward power 5 W PEP at first (50 MHz 0 W), the drive cap (25 at first) until the set holds
P-PWR-1, and the provisional limits S2 2.0, T3 60 °C, maximum continuous TX time 30 s (Annex P
"Measurement build"). It is never a release, so nothing it shows is M4's evidence (0109); it shows
the TX path working early, on the emulator first.

Gates for this route: E-TX (fw's key path), E-PINS, E-GO, and the 0123 values (simulated on the
emulator, from protocol 0.7 on the radio). It does not need E-SET or the board values beyond
P-RF-1 to -3, except where a test uses a value the measurement build does not provide.

| Group | Tests | On the measurement-build route |
|-------|-------|--------------------------------|
| Arm level, no key (judgeable once the route exists, before E-PINS) | T-B10-02, -05, -20; the arm halves of -03 (every reason but `NOT_CALIBRATED`, which the flag replaces), -04, -06 | yes |
| Keyed, using only what the measurement build provides | T-B10-11, -24, -32 (DUC I&Q and the underrun check, 0124: judged with the provisional underrun time, the `KEYED_TIMEOUT` in force), T-B10-07, -10 (unlocked half), -12 (outside the ranges; at 50 MHz the 0 W case holds by the cap), -13, -17, -21 (with `net.hosts`), -25, -26, -27, -29, -33, -34, -35, -36, -38, -40, -43 to -46, -50, -51, -53 | yes, once E-PINS and E-GO allow keying |
| Keyed, with an expected value the provisional limits change | T-B10-09 (5 min expected; the measurement build's maximum TX time is 30 s, so the test runs with the provisional value), -39 (`t_settle` 20 ms simulated in the test; the measurement build has its own) | with the provisional value, noted as such |
| Needs a value the measurement build does not provide | T-B10-06 AM half (P-PWR-2, P-PWR-3), -48 (P-PWR-1 for the mapping; the drive cap applies until it is set) | not until that value is set |
| Needs P-ATU-1 in the build | T-B10-14, -22 (armed half), -23, -28, -30, -31, -47 | no: a measurement build holds no P-ATU-1 |
| Locked behaviour | T-B10-41, -42 | not this route: they need `tx` bit 4 = 0 without the flag, which any build gives |

The P-TIM-2 open point of the first version of this section is settled: fw's measurement build
needs no P-TIM-2 to key, and 0124 names its provisional values and lets the owner's DUC I&Q in
under the flag. So T-B10-11, -24 and -32 are on the route, judged with the provisional underrun
time; their final figures wait for P-TIM-2 on the radio.
