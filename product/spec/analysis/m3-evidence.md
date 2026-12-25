# M3 evidence (for 0092 (a))

> **Update 2026-12-05:** ON8ST accepted every proposed decision 0084–0115 as the answer sheet
> recommends (spec/draft bc0335a; (a) throughout, except 0094 (b), 0113 (c), 0114 (b), 0115 (a)),
> and the 14 emulator tests are numbered (T-A3-E01..E09 → T-A3-69..77, T-B10-E01..E05 →
> T-B10-49..53). Where this file calls those decisions or tests "proposed", they are now accepted
> and in force; the proposed Annex P encodings are in Table P-1.

- Status: analysis, 2026-11-30; gap section 8 and the 70476ff results added 2026-12-01; the counted
  emulator run 85a2c31 added 2026-12-02 (section 9; per test in sections 4 and 6); the runs
  after it, the dedd9601 count and the rerun added 2026-12-25 (section 10; the count's per-row
  results and the rerun's figures pending); the reference-model recount at tb/v1.1 57629d6d added
  2026-12-25 (sections 2, 3, 4, 6, 8, 10). Changes nothing normative. It is the list ON8ST
  closes M3 on, if 0092 (a) is accepted; until then it is a status report. Test outcomes only; no RE content.
- Inputs:
  - the catalogue in the tb tree (`testbench/catalogue/catalogue.json`, built from `spec/draft`
    6c0dec8): targets, needed fixtures, pending Annex P values and whether a test keys;
  - tb's reference-model run at tb/v1.1 0c405a1 (30 Nov 2026, TX unlocked on simulated Annex P
    values), with two later bodies, T-A3-02 and T-A3-18, from tb/v1.1 ddd6bcc (relayed by the
    openg7250 session: every check true, one named part each);
  - the counted emulator run fw-a10d45f-56a7-s4 (image a10d45f, bench 56a7e9c), Safety group
    and the B5 and T-B10 tests, relayed by the openg7250 session; the part texts of T-A3-02 and
    T-A3-18 at tb ddd6bcc from tb's report; tb's reference-model run of the B5 and T-B10 tests at
    tb/v1.1 ae43b50;
  - tb's gap list `testbench/docs/model-coverage.md` (tb/v1.1 28980de, from two fresh runs of
    every bench test at tb/v1.1 70476ff, TX unlocked and locked, parts taken from the runner's
    own record): every part and skip on the model, grouped by the gap behind it (section 8);
  - tb's per-test results of those two runs (153 A3, B11, B5 and B10 ids; bench tb/v1.1 70476ff,
    model 52eb4aa; 1 Dec 2026, sent by tb directly): sections 2, 3 and 6 use them in place of
    ddd6bcc and ae43b50. Three later tb commits (pushed on tb/v1.1) are noted where they apply;
  - tb's reference-model recount (tb/v1.1 57629d6d against 70476ff; rgate my362csg, a plain job, and the quiet rerun my3ayoyf for the timing rows; 25 Dec 2026, relayed by the openg7250 session): three variants, unlocked (`--tx unlocked`), locked (`--tx locked`) and settle (`--tx unlocked --relays settle --t-rf-off-ms 10`, no 70476ff baseline); per row in tb's rows file, kept at `.work/model-recount-57629d6d-rows.tsv` at the repository root (local, not tracked). The rows carry the runner's status only (pass, fail, skip, blocked): a part shows as skip, so a 57629d6d skip of a test that was a part at 70476ff is written "skip (part at 70476ff)"; tb's gap list is not redone at 57629d6d (its content is as at 28980de). Totals: unlocked 309 pass, 1 fail, 121 skip, 1 blocked; locked 195, 0, 112, 125; settle 310, 3, 118, 1; the four fails are timing rows (T-B9-01 unlocked and settle, T-A3-02 and T-B10-40 settle) that pass in the quiet rerun, so 0 fails in all three variants; 432 rows against 300 (132 new, none removed, 19 changed): sections 3, 4 and 6 count it, with 70476ff where it differs.
- Words: **pass**, the body ran and every check passed; **part**, every check that ran passed,
  but the claim has parts the model cannot run (the runner reports skip, never pass);
  **skip**, nothing of the test runs there; **no body**, no test code yet.

## 1. What 0092 (a) asks

1. On the reference model and the emulator: every T-A3 test, the safety tests of B5 and the
   T-B10 tests that do not need a calibrated radio pass.
2. On the radio, RF in the safe state, dummy loads: the A3.6 pin levels within 20 µs (scope), the
   unexpected-stop timing (drill F3 item 5), the reset flags (P-SYS-2), the counters over a
   `RESTART` and a watchdog reset (P-SYS-9, T-A3-60).
3. A list of what was not shown.

Keying on the radio is not part of M3. Most tests below also key (the last column), and their
radio run waits for `tx` bit 4, the freeze rule of Annex P, and for 0093.

## 2. Summary

| Set | Pass | Part | Skip | No body | Not run |
|---|---|---|---|---|---|
| 58 radio-target M3 tests (50 T-A3, 8 T-B11) on the reference model (70476ff) | 47 | 11 | 0 | 0 | — |
| The same 58 on the reference model (57629d6d, unlocked; section 3) | 47 | 11 (skip in the rows; parts by tb's answer, section 3) | — | 0 | — |
| B5 and T-B10 tests in the counted emulator run 85a2c31 (section 6) | 16 | — | 2 (T-B10-01, -16) | — | 9 blocked |
| 21 B5 and T-B10 tests on the reference model (section 6; 70476ff, and unchanged at 57629d6d) | 20 | — | 1 (T-B10-01, not applicable) | — | — |
| 12 emulator-target T-A3 tests on the emulator (85a2c31) | 7 | — | 3 | — | 2 out of v1.0 scope (T-A3-07, -42; 0030) |
| Counted emulator run 85a2c31 (2 Dec), A2, A3, B5, B11 (section 9) | 33 | — | 13 | — | 2 blocked; 1 fail (T-B5-12, fixed in fw/v2 189be1f) |
| dedd9601 count, A2, A3, B5, B11 (section 10) | see section 10 | — | — | — | the rerun on 6185106c or later pending |
| Radio | — | — | — | — | all (not yet) |

Also in the emulator's Safety group, outside these sets: T-B11-03, T-B11-04 and T-EMU-IDLE pass;
T-A3-51 is skipped there by target (needs-radio) and passes on the reference model.

## 3. The 58 radio-target tests on the reference model

Updated 2026-12-25: the reference-model column is tb's recount at tb/v1.1 57629d6d (inputs; jobs
my362csg and my3ayoyf), unlocked, with 70476ff where it differs and the settle variant where it
differs from unlocked. Six tests changed against 70476ff: T-A3-02, -53 and -57 pass (parts at
70476ff); T-A3-13, -16 and -25 are parts unlocked (passes at 70476ff; T-A3-13 passes on the settle
variant). tb's answers (relayed by openg7250, 2026-12-25): their unlocked skips are parts, not
runner skips (each row's own checks ran and passed, and it names one part that cannot run); in
the last column. On the settle variant T-A3-54 and -56 pass whole (parts unlocked). The emulator column is the dedd9601 count (section 10), where a test
ran there ("not in the count": a needs-radio test, judged on the model and later the radio). The
rerun on 6185106c or later replaces it.

"Missing for M3" is what item 1 of 0092 (a) still needs: nothing for a pass; for a part or a
skip, either the missing piece is built or ON8ST accepts it as not shown (item 3); a test with no
body needs one. The last column is what its later radio run needs, from the catalogue.

| Test | Subject (catalogue title, shortened) | Reference model (57629d6d; 70476ff where it differs) | Emulator, dedd9601 count (section 10) | Missing for M3 (0092 (a)) | On the radio later: needs |
|---|---|---|---|---|---|
| T-A3-01 | Each drop event of Table A3-1 unkeys, disarms, issues a new token and … | skip (part at 70476ff, as tb's results of 1 Dec give it; the rows file has fail there) | not in the count | each part: shown where section 8 says, or listed as not shown (0092 item 3): row 13 FAULT (a TX path found not blocked, A3.7): no way to cause it here; row 9 SESSION_CHANGED: an address change while armed and keyed; T-A1-30 and T-B3-25 judge it | keying (calibrated radio, after Annex P) |
| T-A3-02 | Each limit row of Table A3-2 gives its action and recovery, and the … | pass (part at 70476ff); settle: fail under load, pass in the quiet rerun my3ayoyf | not in the count | nothing: it passes at 57629d6d (unlocked). At 70476ff the part was forward power still over 200 ms after REDUCE (UNKEY 200-210 ms), the model's REDUCE always bringing the PA inside the bound | keying (calibrated radio, after Annex P); fixtures sensor.set |
| T-A3-04 | A class 1 fault clears only with the current code and only when the … | pass | not in the count | nothing | keying (calibrated radio, after Annex P) |
| T-A3-05 | A class 2 fault clears only by reset and is detected again at … | pass | not in the count | nothing | keying (calibrated radio, after Annex P) |
| T-A3-08 | While keyed, a DUC0 retune inside the same transmit range and RF-path … | part | not in the count | each part: shown where section 8 says, or listed as not shown (0092 item 3): that the retune is followed (the DUC0 frequency in use) is not visible here: neither the reference model nor the emulator offers the frequency in use; judged: no unkey | keying (calibrated radio, after Annex P) |
| T-A3-09 | While keyed, a DUC0 change to another `tx_band` entry, or out of all … | pass | not in the count | nothing | keying (calibrated radio, after Annex P); fixtures hw.observe |
| T-A3-10 | While keyed, an Alex word or step-attenuator change in the High … | part | not in the count | each part: shown where section 8 says, or listed as not shown (0092 item 3): a register write that switches an RF-path relay: the antenna is read-only until P-ANT-1 and the ATU network is not addressable, so no such register exists yet; a controller ANT or ATU press (ctrl.set): not modelled | keying (calibrated radio, after Annex P); fixtures ctrl.set, hw.observe |
| T-A3-11 | SWR above S1 caps forward power at `P_swr` to the end of the … | pass | not in the count | nothing | keying (calibrated radio, after Annex P); values P-PWR-2; fixtures sensor.set |
| T-A3-12 | PA temperature above T2 caps power at `P_temp` | part | not in the count | each part: shown where section 8 says, or listed as not shown (0092 item 3): a spike shorter than the filter time constant does not cap: the model has no temperature filter (P-SEN-4) | keying (calibrated radio, after Annex P); values P-PWR-2; fixtures sensor.set |
| T-A3-13 | Under a received flood at line rate to every open port, the watchdog, … | part (pass at 70476ff); settle: pass | skip (ek) | nothing on the model: the one part, the flood at line rate, is load-dependent (tb: 629 Mbit/s reached unlocked; the settle variant reached 1096 Mbit/s and passed, 70476ff 1189); every other check ran and passed | keying (calibrated radio, after Annex P) |
| T-A3-14 | With a class 1 and a class 2 code flagged, `FAULT_CLASS` is 2 and … | pass | not in the count | nothing | keying (calibrated radio, after Annex P) |
| T-A3-16 | A PTT bit held at 1 while PA enable is 0, while EER or a DUC rate … | part (pass at 70476ff); settle: skip | not in the count | the one part, by 0084: the condition cannot clear under a held PTT (tb); the other conditions and the unarmed case are judged. Listed as not shown on the model (0092 item 3) unless a pass comes | keying (calibrated radio, after Annex P) |
| T-A3-17 | `ATU_TUNE` = 1 while the owner is keyed with PTT, CWX or KEY is … | pass | not in the count | nothing | keying (calibrated radio, after Annex P) |
| T-A3-18 | In a tune cycle the drive is at the tune power before RF starts and … | pass | not in the count | nothing | keying (calibrated radio, after Annex P); values P-ATU-1; fixtures hw.observe |
| T-A3-19 | After an unkey no RF-path relay moves until forward power is below … | pass | not in the count | nothing | keying (calibrated radio, after Annex P); values P-RF-3, P-RF-2; fixtures sensor.set, hw.observe |
| T-A3-20 | A High Priority packet with a DUC0 frequency in another `tx_band` … | pass | not in the count | nothing | keying (calibrated radio, after Annex P); values P-RF-2; fixtures hw.observe |
| T-A3-21 | At a key the T/R relay and the RX attenuator during TX reach their TX … | pass | not in the count | nothing | keying (calibrated radio, after Annex P); fixtures hw.observe |
| T-A3-22 | Decaying RF within `t_blank` after a normal unkey gives no … | pass | not in the count | nothing | keying (calibrated radio, after Annex P); values P-SEN-3 |
| T-A3-23 | `FAULT_CLEAR` less than 10 s after the latest fault entry is rejected … | pass | not in the count | nothing | keying (calibrated radio, after Annex P) |
| T-A3-24 | The third `SWR_REPEATED` entry since power-on gives `FAULT_CLASS` 2 … | pass | not in the count | nothing | keying (calibrated radio, after Annex P); fixtures power.cycle, sensor.set |
| T-A3-25 | While keyed, a retune inside one `tx_band` entry that would make the … | part (pass at 70476ff); settle: skip | not in the count | the one part, by 0103: no retune inside one `tx_band` entry, finer segments waiting for P-ATU-1 (tb); the retune to another entry while keyed is judged (it unkeys with reason 6). Listed as not shown on the model (0092 item 3) unless a pass comes | keying (calibrated radio, after Annex P) |
| T-A3-26 | After an unkey, a session end and a takeover, the DUC FIFO is empty: … | pass | not in the count | nothing | keying (calibrated radio, after Annex P); fixtures time.scale |
| T-A3-27 | With DDC0 at 7.1 MHz and DUC0 at 14.2 MHz, unkeyed, the RF path is in … | pass | not in the count | nothing | keying (calibrated radio, after Annex P); values P-RF-2 |
| T-A3-28 | Unkeyed, a DUC0 change into another `tx_band` entry moves no relay, … | pass | not in the count | nothing | keying (calibrated radio, after Annex P); fixtures hw.observe |
| T-A3-29 | A High Priority packet with a DUC0 change that needs other relays and … | pass | not in the count | nothing | keying (calibrated radio, after Annex P); fixtures hw.observe |
| T-A3-30 | A PTT 0→1 edge within `t_rf_off` after an unkey keys only after RF … | part | not in the count | each part: shown where section 8 says, or listed as not shown (0092 item 3): 'the deferred changes and the settle time': the TX-side deferred fields are ignored on the G7250, so only RF gone and the settle are judged | keying (calibrated radio, after Annex P); values P-RF-3 |
| T-A3-31 | A limit trip with action `FAULT` (PA temperature above T4) drops the … | pass | not in the count | nothing | keying (calibrated radio, after Annex P); values P-PWR-2; fixtures sensor.set |
| T-A3-32 | In class AM at full drive, a carrier with 100 % sine modulation and … | pass | not in the count | nothing | keying (calibrated radio, after Annex P); values P-PWR-3 |
| T-A3-33 | With a detector model without envelope samples, AM is held to a mean … | pass | not in the count | nothing | keying (calibrated radio, after Annex P); values P-PWR-2; fixtures sensor.set |
| T-A3-34 | CW break-in with element gaps shorter than the hang delay for 5 min … | pass | not in the count | nothing | keying (calibrated radio, after Annex P); fixtures time.scale |
| T-A3-35 | A key whose only relay movement is the T/R relay and the RX … | pass | not in the count | nothing | keying (calibrated radio, after Annex P); fixtures hw.observe |
| T-A3-36 | With a mean-only detector model and `LIMIT_FWD_POWER` = 10 000 mW: … | part | not in the count | each part: shown where section 8 says, or listed as not shown (0092 item 3): the same bounds with the 10 W as the persistent C-3 value (a management write) and on TCI (G7250_LIMIT, level 2 after G6): not run in this test | keying (calibrated radio, after Annex P); values P-PWR-2; fixtures sensor.set |
| T-A3-37 | With a session power limit below the ATU profile's tune power, the … | pass | not in the count | nothing | keying (calibrated radio, after Annex P); values P-ATU-1; fixtures hw.observe |
| T-A3-39 | With a mean-only detector model, *L* = 100 W and class SSB, voice … | pass | not in the count | nothing | keying (calibrated radio, after Annex P); fixtures sensor.set |
| T-A3-40 | With a mean-only detector model and class CW declared, SSB I&Q with a … | pass | not in the count | nothing | keying (calibrated radio, after Annex P); fixtures sensor.set |
| T-A3-41 | With a mean-only detector model and class AM, a 25 W carrier … | pass | not in the count | nothing | keying (calibrated radio, after Annex P); fixtures sensor.set |
| T-A3-43 | With DDC0 at 7.1 MHz and DUC0 at 14.2 MHz, `ATU_TUNE` switches the RF … | pass | not in the count | nothing | keying (calibrated radio, after Annex P); values P-RF-2 |
| T-A3-44 | With forward power held above `P_rf_off` after a normal unkey, after … | pass | not in the count | nothing | keying (calibrated radio, after Annex P); values P-RF-3; fixtures sensor.set, hw.observe |
| T-A3-45 | During the bounded wait of a PTT edge that needs the TX state, a DDC0 … | pass | not in the count | nothing | keying (calibrated radio, after Annex P) |
| T-A3-46 | With CW break-in and a hang delay of 200 ms, SEND and the T/R relay … | pass | not in the count | nothing | keying (calibrated radio, after Annex P); fixtures hw.observe |
| T-A3-48 | With CW break-in (hang delay 200 ms) and CWX, KEY and the hardware … | pass | not in the count | nothing | keying (calibrated radio, after Annex P) |
| T-A3-49 | With CW break-in (hang delay 200 ms), in a 100 ms gap between … | pass | not in the count | nothing | keying (calibrated radio, after Annex P); fixtures hw.observe |
| T-A3-50 | `ATU_TUNE` = 0 from the owner is accepted while the tune cycle keys … | pass | not in the count | nothing | keying (calibrated radio, after Annex P) |
| T-A3-51 | With break-in and a hang delay of 5000 ms written, the hang delay in … | pass | skip (ek) | nothing | keying (calibrated radio, after Annex P); fixtures hw.observe |
| T-A3-52 | With DDC0 at 7.1 MHz and DUC0 at 14.2 MHz, a PTT 0→1 edge arriving … | pass | not in the count | nothing | keying (calibrated radio, after Annex P); values P-RF-3, P-RF-2 |
| T-A3-53 | With `t_blank` below the gap between elements (reference model): with … | pass (part at 70476ff; pass 8/8 since tb 7b63690 with cfc5906) | not in the count | nothing | keying (calibrated radio, after Annex P); values P-SEN-3; fixtures hw.observe |
| T-A3-54 | With DDC0 changed while keyed (receive frequency only) and a PTT 0→1 … | skip (part at 70476ff); settle: pass | not in the count | nothing: it passes on the settle variant at 57629d6d (`--relays settle`, section 8 group 11), the model whose relays cannot be commanded again before they settle | keying (calibrated radio, after Annex P); fixtures hw.observe |
| T-A3-55 | With break-in and a hang delay of 500 ms: High Priority packets in a … | pass | not in the count | nothing | keying (calibrated radio, after Annex P) |
| T-A3-56 | With a DUC0 change that needs another RF-path state sent with a PTT … | part (as at 70476ff); settle: pass, whole | not in the count | nothing: the settle variant judges the bound part (tb): a PTT edge with CWX held lands past `t_rf_off` + `t_settle`; the PTT is refused at the bound, nothing keys with PTT released and CWX still held, a new CWX edge keys; an edge that does not land past the bound records a part and cannot pass. Unlocked the bound half stays a part ("needs a model started with --relays settle"), locked it is blocked | keying (calibrated radio, after Annex P); values P-RF-2 |
| T-A3-57 | Level 1, a P2 host sending CW as DUC I&Q with PTT, zero samples (I = … | pass (part at 70476ff) | not in the count | nothing: it passes at 57629d6d. At 70476ff the part was zero samples fed during an underflow shorter than the underrun time | keying (calibrated radio, after Annex P); values P-SEN-3, P-TIM-2 |
| T-B11-02 | A truncated High Priority packet with PTT set does not key | pass | not in the count | nothing | none (runs on an uncalibrated radio) |
| T-B11-06 | DUC I&Q arriving faster than 192 ksps loses whole packets only | pass | not in the count | nothing | keying (calibrated radio, after Annex P) |
| T-B11-08 | Datagrams to port 1028 and other closed ports get no reply from the … | pass | pass | nothing | none (runs on an uncalibrated radio) |
| T-B11-10 | With a host that numbers its High Priority packets, a duplicate or … | pass | not in the count | nothing | none (runs on an uncalibrated radio) |
| T-B11-11 | With unnumbered High Priority packets, PTT 1, 0, 1 within 5 ms keys … | pass | not in the count | nothing | keying (calibrated radio, after Annex P) |
| T-B11-14 | Numbered packets 1, 2: unnumbered rule still applies (a PTT edge 5 ms … | pass | not in the count | nothing | keying (calibrated radio, after Annex P) |
| T-B11-15 | In numbered mode after 1000 a host restarts at 1: packets 1 to 4 are … | pass | not in the count | nothing | keying (calibrated radio, after Annex P) |
| T-B11-16 | In numbered mode while keyed by PTT, an older packet with PTT 0 is … | pass | not in the count | nothing | keying (calibrated radio, after Annex P) |

## 4. The 12 emulator-target T-A3 tests

| Test | Subject (catalogue title, shortened) | Emulator (85a2c31, 2 Dec) | dedd9601 count (section 10) | Missing for M3 (0092 (a)) |
|---|---|---|---|---|
| T-A3-03 | A `LIMIT_<name>` write looser than the persistent value (C-3) is … | pass | pass | nothing |
| T-A3-06 | After power-on and after every session end the state of A3.6 holds. … | pass | pass | nothing |
| T-A3-07 | Not in v1.0 (0030). Controller PTT and KEY inputs are reported and … | not in the run; out of v1.0 scope | not in the count | nothing for M3: not in v1.0 (0030: local PTT and KEY not used) |
| T-A3-15 | A processor watchdog reset seen at start-up gives … | pass | pass | nothing |
| T-A3-38 | After a power-on, a processor watchdog reset and a `RESTART` while … | skip | pass | nothing: it passes in the dedd9601 count (ek), and the reference model passes it unlocked (below) |
| T-A3-42 | Not in v1.0 (0030). With level 1 active and armed: KEY keys only … | not in the run; out of v1.0 scope | not in the count | nothing for M3: not in v1.0 (0030: local PTT and KEY not used) |
| T-A3-47 | A drop event while not armed that does not end the session (`TX_ARM` … | pass | pass | nothing |
| T-A3-58 | v1.0 (0030): with level 1 active, armed and unarmed, with and without … | pass | pass | nothing |
| T-A3-59 | With a simulated supply-configuration mismatch, and with a time-out, … | pass | pass | nothing |
| T-A3-60 | Needs the radio (P-SYS-9): after two `SWR_REPEATED` entries, a … | skip | skip (repro) | the radio check of P-SYS-9 (section 5) |
| T-A3-61 | Not armed: forcing the level at each pin of Table A3-6b (PF4, PF6, … | pass | pass | nothing |
| T-A3-62 | Unexpected stop (emulator, pending the fault fixture that raises an … | skip | skip (repro) | the `cpu.fault` fixture; drill F3 item 5 on the radio (section 5) |


On the reference model (70476ff; unlocked, locked):
- pass on both: T-A3-03, -06, -15, -47, -58. T-A3-03 and -15 pass on the emulator too
  (85a2c31);
- T-A3-38: pass unlocked; the locked part ("a `RESTART` while armed") needs TX, which the
  unlocked instance shows;
- T-A3-60: blocked unlocked (armed), part locked; the part needs the radio (P-SYS-9);
- T-A3-59, -61, -62: skip on both; they need emulator fixtures (`supply.sim`, `gpio.force`,
  `cpu.fault`). On the emulator (85a2c31) T-A3-59 and -61 pass; T-A3-62 still skips there.

At tb/v1.1 57629d6d (the recount; unlocked, locked, settle) these are as at 70476ff: T-A3-03, -06,
-15, -47 and -58 pass in all three; T-A3-38 pass, skip, pass; T-A3-60 blocked, skip, blocked;
T-A3-59, -61 and -62 skip in all three. The rows numbered since 70476ff, T-A3-63 to -82, on the
model at 57629d6d (unlocked, the settle variant the same for each; locked after the semicolon):
- pass unlocked: T-A3-63, -64, -67, -68 (locked blocked); T-A3-65, -69, -70, -75, -76 (locked
  skip); T-A3-74, -77, -78 (locked pass);
- skip in all three: T-A3-66, -71, -72, -73, -79, -80, -81, -82.

The emulator column is the counted run 85a2c31 (section 9). Against fw-a10d45f-56a7-s4, T-A3-03, -15
and -59 now run and pass, and T-A3-38 now runs and skips.

T-A3-07 and T-A3-42 are out of v1.0's scope (0030: the controller PTT and the KEY input are not
used in v1.0), as are T-B10-15 and T-B10-37 for the same reason; they do not count as missing
for M3.

## 5. Item 2 of 0092 (a): the radio checks without RF

| Check | Where it stands | Missing |
|---|---|---|
| A3.6 pin levels within 20 µs of the boot stage's first instruction (0045) | not yet | a scope on the RF control pins of Table A3-6b, the radio in the safe state |
| Unexpected-stop timing (drill F3 item 5; 0075) | not yet; emulator T-A3-62 skipped (above) | drill F3's own go from ON8ST (0076), a build that reads an unmapped address |
| Reset flags name each cause (P-SYS-2) | not yet | the radio check of Table P-1 P-SYS-2 |
| Counters over a `RESTART` and a watchdog reset (P-SYS-9; T-A3-60) | not yet; T-A3-60 not in the emulator run | the radio check of Table P-1 P-SYS-9 |

## 6. The safety tests of B5 and the T-B10 tests (item 1 of 0092 (a))

Counted emulator run 85a2c31 (2 Dec 2026, relayed by emu; section 9). Its statuses for these tests
are those of fw-a10d45f-56a7-s4; T-B10-01, -16 and -18 are added, which now run. "Blocked": the run
stopped the test at a missing Annex P value before it started.

| Test | Emulator (85a2c31) | dedd9601 count (section 10) | Missing for M3 (0092 (a)) |
|---|---|---|---|
| T-B5-01 | pass | pass | nothing |
| T-B5-02 | pass | pass | nothing |
| T-B5-05 | pass | pass | nothing |
| T-B5-10 | pass | pass | nothing |
| T-B5-11 | blocked: P-RX-2 (DDC0 not offered until the FPGA frame is set, B6.1; 0042) | blocked (repro) | nothing on the reference model (pass, below); on the emulator it waits for P-RX-2 (a receive test) |
| T-B5-20 | pass | pass | nothing |
| T-B5-21 | blocked: `tx` bit 4 = 0 (TX locked until the calibration set is complete, Annex P) | blocked (repro) | nothing on the reference model (pass, below); on the emulator it waits for the calibration set |
| T-B5-22 | pass | pass | nothing |
| T-B10-01 | skip (not applicable, as on the reference model) | skip (repro) | nothing for M3 if ON8ST agrees (answer sheet item 31) |
| T-B10-03 | pass | pass | nothing |
| T-B10-08 | pass | pass | nothing |
| T-B10-16 | skip | pass | nothing: it passes on the reference model (below) |
| T-B10-18 | blocked: `tx` bit 4 = 0 | blocked (repro) | nothing: it passes on the reference model (below) |
| T-B10-19 | pass | pass | nothing |
| T-B10-41 | pass | pass | nothing |
| T-B10-42 | pass | pass | nothing |
| T-B10-L01, -L07, -L09, -L11, -L13 | pass | pass (all five) | nothing |
| T-B10-33, -43, -44, -45, -46, -47 | blocked: `tx` bit 4 = 0 | 33 pass; 43 pass; 44 fail (ek); 45 pass; 46 pass; 47 blocked (repro) | none for M3: they key, so they need a calibrated radio, which 0092 item 1 leaves out; their reference-model results come from tb with TX unlocked |

**On the reference model** (tb/v1.1 70476ff, model 52eb4aa, 1 Dec 2026, sent by tb directly;
it replaces the ae43b50 run; the column "57629d6d" is tb's recount of 25 Dec (see the inputs),
given as unlocked, locked, settle). The 21 B5 and T-B10 tests of v1.0 that need no calibrated radio
(catalogue target emulator or host), plus T-B10-33 and -43 to -47, run twice: with TX unlocked
on simulated Annex P values (`--tx unlocked`), and locked in factory state (`--tx locked`). A
TX-locked test (the state before calibration) counts on the locked instance and fails on the
unlocked one by design; every other test counts on the unlocked one, or on the locked one where
the unlocked one is blocked.

| Test | Unlocked (70476ff) | Locked (70476ff) | 57629d6d | Counts | Missing for M3 (0092 (a)) |
|---|---|---|---|---|---|
| T-B5-01 | pass | pass | pass, pass, pass | pass | nothing |
| T-B5-02 | pass | pass | pass, pass, pass | pass | nothing |
| T-B5-05 | pass | pass | pass, pass, pass | pass | nothing |
| T-B5-10 | pass | pass | pass, pass, pass | pass | nothing |
| T-B5-11 | pass | pass | pass, pass, pass | pass | nothing |
| T-B5-20 | pass | pass | pass, pass, pass | pass | nothing |
| T-B5-21 | pass | blocked (`tx` bit 4 = 0) | pass, blocked, pass | pass | nothing |
| T-B5-22 | pass | pass | pass, pass, pass | pass | nothing |
| T-B10-01 | skip | skip | skip, skip, skip | skip (not applicable) | nothing for M3 if ON8ST agrees: the claim is about a build without TX, and every r1.0 build reports `tx` bit 1 = 1 (0036; catalogue note) |
| T-B10-03 | pass | pass | pass, pass, pass | pass | nothing |
| T-B10-08 | pass | pass | pass, pass, pass | pass | nothing |
| T-B10-16 | pass | part: the unkey between T and T + 10 ms: no arm here (record tx bit 4 = 0) | pass, skip, pass | pass | nothing |
| T-B10-18 | pass | blocked (`tx` bit 4 = 0) | pass, blocked, pass | pass | nothing |
| T-B10-19 | pass | pass | pass, pass, pass | pass | nothing |
| T-B10-41 | fail by design (TX-locked test) | pass | skip, pass, skip | pass | nothing |
| T-B10-42 | fail by design (TX-locked test) | pass | skip, pass, skip | pass | nothing |
| T-B10-L01 | fail by design (TX-locked test) | pass | skip, pass, skip | pass | nothing |
| T-B10-L07 | fail by design (TX-locked test) | pass | pass, pass, pass | pass | nothing |
| T-B10-L09 | pass | pass | pass, pass, pass | pass | nothing |
| T-B10-L11 | fail by design (TX-locked test) | pass | skip, pass, skip | pass | nothing |
| T-B10-L13 | pass | pass | pass, pass, pass | pass | nothing |
| T-B10-33, -43, -44, -45, -46, -47 | pass | blocked (`tx` bit 4 = 0) | pass, blocked, pass | pass (keying; outside 0092 item 1, recorded) | nothing for M3 |

On the reference model: 20 of the 21 pass and T-B10-01 is skipped as not applicable; every one
has a body now. At 57629d6d the counting is the same; the TX-locked tests T-B10-41, -42, -L01 and
-L11 skip on the unlocked model where they failed there by design at 70476ff, and T-B10-L07 passes
on it; T-B10-16's locked part shows as skip. T-B10-15 and -37 are out of v1.0's scope (0030).

## 7. Candidates for item 3 (not shown)

The parts and skips of sections 3 and 4 that the model cannot run, grouped by gap in section 8.
Each is either shown later where section 8 says, or accepted by ON8ST as not shown when M3
closes. Section 8 also lists the parts that are no gap (group 14).

## 8. What is missing to show it, by gap

From tb's `testbench/docs/model-coverage.md` (tb/v1.1 28980de; run at tb/v1.1 70476ff). The
group numbers are tb's. Only the tests of sections 3 to 6 are listed; the column "Shown by" is
where the missing piece can be shown. A test can sit in two groups (T-A3-01, T-A3-10).

| Gap (tb group) | M3 tests and their part | Shown by |
|---|---|---|
| 1 The KEY input | none in sections 3 to 6: KEY is not in v1.0 (0030), the bodies run the CWX half | — (M4: T-B10-24, -34, -35, -36) |
| 2 The receiver (DDC0 samples zero; no frequency in use) | T-A3-08: the retuned DUC0 frequency in use | the radio, or a fixture that reports the frequency in use; else not shown |
| 3 P-SEN and P-PWR values | T-A3-12: a spike shorter than the PA temperature filter (P-SEN-4; the model has no filter) | a model filter on a simulated P-SEN-4, or the radio once P-SEN-4 is set |
| 4 The PA's time course (linear, instant PA; no sample values) | T-A3-02: forward power over the bound 200 ms after `REDUCE` (the model's `REDUCE` always succeeds); T-A3-57: zero samples during an underflow shorter than the underrun time | a model PA with a time course, the emulator, or the radio after Annex P |
| 5 The controller (`ctrl.set`) | T-A3-10: a controller ANT or ATU press | the emulator or the radio with the controller; else not shown |
| 6 The RF-path relay register | T-A3-10: a register write that switches an RF-path relay; none exists until P-ANT-1, and the ATU network is not addressable | nothing to show before P-ANT-1 or P-ATU-1 exists |
| 7 Level 2 (TCI, after G6) | T-A3-36: the same bounds on TCI (`G7250_LIMIT`) | after G6; not in M3's level 1 scope |
| 9 Emulator-only fixtures | T-A3-59 (`supply.sim`, skip); T-A3-61 (`gpio.force`, skip on the model, pass on the emulator, section 4); T-A3-62 (`cpu.fault`, the unexpected stop itself) | the emulator (T-A3-61 done); T-A3-62 also by drill F3 (section 5) |
| 11 A model with other options | T-A3-54 (`--relays settle`: relays that cannot be commanded again before they settle); T-A3-38 and T-A3-51 (`--tx unlocked` on a locked model) | a model started with that option: section 3's T-A3-54 part "not offered by the model" is offered now |
| 12 Not modelled | T-A3-01: row 13 `FAULT`, a TX path found not blocked (A3.7), cannot be caused; T-A3-56: a PTT refused at the bound with RF held past it (not built yet) | T-A3-56: a model extension (`sensor.set` while a PTT waits); T-A3-01 row 13: the emulator, if a fixture can cause it; else not shown |
| 13 Radio only | T-A3-60: the fault entry counter over `RESTART` and a watchdog reset (P-SYS-9) | the radio check of P-SYS-9 (section 5) |
| 14 The test's own scope (no gap) | T-A3-01 row 9 `SESSION_CHANGED` (judged by T-A1-30 and T-B3-25); T-A3-30 the deferred TX-side fields (ignored on the G7250) | nothing: not candidates for item 3 |

Groups 8 (a second host) and 10 (DHCP) block no test of sections 3 to 6.

**The recount at 57629d6d** (section 3) against this list, which tb has not redone: T-A3-02 (group
4) and T-A3-57 (group 4) pass, so their parts are judged; T-A3-54 (group 11) passes on the settle
variant, so its part is shown; T-A3-56 (group 12) passes whole on the settle variant, so its bound
part is judged there (tb). New parts not in the list: T-A3-13 (the flood at line rate,
load-dependent), T-A3-16 (by 0084) and T-A3-25 (by 0103; section 3). The other parts stand as
listed.

**The Alex words.** Under spec ef61499 the Alex 0/1 words are ignored and are no RF-path
change. tb's run leaves no part for them: T-A3-10, T-A3-49 and T-A3-55 judge "no effect" on the
model. The Alex parts in section 3 (T-A3-10, -49, -55; ddd6bcc) are no longer candidates for
item 3.

**Settled by tb's 70476ff results** (1 Dec 2026):
- T-A3-53: its break-in-clear part is judged since tb 7b63690 (with cfc5906):
  pass 8/8. At 70476ff it is still a part; at 57629d6d it passes (section 3).
- T-A3-18, T-A3-25 and T-A3-37 are whole passes on the unlocked model (15, 6 and 10 checks), so
  tb's list names them in no group. At 57629d6d T-A3-25 is a part unlocked, by 0103 (section 3;
  tb's answer).
- T-A3-13, T-A3-26, T-B11-06, T-B10-01, T-B10-16 and T-B10-18 all have bodies. All but T-B10-01
  pass; T-B10-01 is skipped as not applicable (section 6).

**Outside sections 3 to 6** (see `analysis/m4-evidence.md`): T-B10-06, -13, -21, -24, -30, -32, -34,
-35 and -36, T-B11-04 and T-B5-23 also have parts in tb's list (groups 1, 4, 8, 9, 10, 12, 14). T-B11-04's
port-1029 parts are judged since tb 2b0db62 (pass 11/11).

## 9. The counted emulator run 85a2c31 (2 Dec 2026)

As relayed by the openg7250 session: the soft recount plus the quiet part, 223 tests. 149 pass,
1 fail, 56 skip, 17 blocked, 0 error. It is the first counted run since fw-a10d45f-56a7-s4
(section 4's emulator column). Per chapter (M3's in bold):

| Chapter | Pass | Fail | Skip | Blocked |
|---|---|---|---|---|
| A1 | 48 | — | 17 | — |
| **A2** | 8 | — | — | — |
| **A3** | 7 | — | 4 | — |
| B3 | 27 | — | 3 | 1 |
| B4 | 13 | — | — | — |
| **B5** | 13 | 1 | 6 | 2 |
| B6 | 6 | — | 7 | 7 |
| B7 | 2 | — | — | — |
| B8 | 9 | — | — | — |
| B10 | 10 | — | 2 | 7 |
| **B11** | 5 | — | 3 | — |
| the 14 proposed emulator tests (Annex X3) | — | — | 14 | — |

- **The one fail**, T-B5-12, is its `CAP_REQUEST` answer on a slow link. It is fixed in fw/v2
  189be1f, whose counted run's soft part has 0 moves against it; its quiet part is still to come.
- The 14 proposed emulator tests (T-A3-E01 to -E09, T-B10-E01 to -E05) skip: each needs the TX
  path (M4) for the halves it can judge.
- **Per test:** sections 4 and 6 now show 85a2c31's statuses (emu's list, 2 Dec). T-B5-12, the fail,
  is outside section 6's safety set (it is B5.8's slow-link answer).

**The dedd9601 count by chapter** (2026-12-24 to 25; section 10 for the builds, the run ids, the
joining rule and every non-pass row of M3's chapters, in bold), against 85a2c31 above:

| Chapter | Pass | Fail | Skip | Blocked | Error |
|---|---|---|---|---|---|
| A1 | 71 | 3 | 19 | 1 | 1 |
| **A2** | 10 | 1 | — | — | — |
| **A3** | 19 | 2 | 7 | 2 | 1 |
| B2 | 2 | — | — | — | — |
| B3 | 30 | 1 | — | 1 | 1 |
| B4 | 19 | — | — | — | — |
| **B5** | 19 | — | 2 | 3 | 1 |
| B6 | 13 | 1 | 2 | 12 | — |
| B7 | 5 | — | — | — | — |
| B8 | 13 | — | 6 | — | — |
| B9 | 4 | 1 | 1 | — | — |
| B10 | 20 | 7 | 2 | 5 | — |
| **B11** | 8 | 2 | 1 | — | — |
| T-EMU (the emulator's own) | 4 | — | — | — | — |
| total | 237 | 18 | 40 | 24 | 4 |

The 14 proposed emulator tests of 85a2c31 are numbered since (T-A3-69 to -77, T-B10-49 to -53) and
run in the count (on the keying build but T-A3-74 and -77, on the plain image): all pass but
T-A3-76 (fail, section 10) and T-B10-51 (fail, `analysis/m4-evidence.md` section 8). The rerun on
6185106c or later is pending.

## 10. Counted runs after 85a2c31, the dedd9601 count and the rerun (2026-12-25)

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
is in the per-row tables below, and its evidence is the rerun.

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

For M3 (0092 (a)) this leaves, as of 2026-12-25:
- **Item 1, emulator half:** sections 4 and 6 carry the dedd9601 count's column beside 85a2c31's,
  and the tables below hold its A2, A3, B5 and B11 rows; the runs of 2026-12-20 and 2026-12-21 stay
  by their totals; the rerun on 6185106c or later carries T-A3-76, T-A3-79, T-A3-81 keyed
  and the A3 rows with keyed halves (the emulator keying build). T-A3-82 waits on emu's stall
  fixture.
- **Item 1, reference-model half:** section 3 counts tb/v1.1 57629d6d (the recount, jobs
  my362csg and my3ayoyf; 0 fails in the three variants once the timing rows pass in the quiet
  rerun). T-A3-13, -16 and -25 are parts unlocked where they passed at 70476ff (section 3: the
  flood below line rate, 0084, 0103); T-A3-56's bound part is judged on the settle variant.
- **Item 2:** the radio checks without RF (section 5) wait on the radio: the A3.6 pin levels,
  drill F3 item 5, P-SYS-2, P-SYS-9 and T-A3-60.
- **Item 3:** the not-shown list (section 7) is drawn up after the rerun and the radio days.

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

A2 and A3: 42 rows; pass 29: T-A2-01, T-A2-05, T-A2-08, T-A2-09, T-A2-10, T-A2-11, T-A2-13, T-A2-15, T-A2-16, T-A2-17, T-A3-03, T-A3-06, T-A3-15, T-A3-38, T-A3-47, T-A3-58, T-A3-59, T-A3-61, T-A3-66, T-A3-69, T-A3-70, T-A3-71, T-A3-72, T-A3-73, T-A3-74, T-A3-75, T-A3-77, T-A3-78, T-A3-80.

| Test | dedd9601 (status, build: reason as recorded) | Since (commits that bear on it; the rerun judges) |
|---|---|---|
| T-A2-07 | fail (repro): the new owner's first status came after 300 ms (limit 150 ms) | bench c872817a |
| T-A3-13 | skip (ek): the keyed-timeout case needs an event this run's logs do not carry | — |
| T-A3-51 | skip (ek): a bench fixture call ran over its time limit (the emulator ran slower than real time): not evidence either way | — |
| T-A3-60 | skip (repro): the power-cycle part needs the radio (P-SYS-9) | — |
| T-A3-62 | skip (repro): the remaining fault cases (boot-stage fault, stretched erase, torn word, keyed part) are not offered on the emulator | — |
| T-A3-63 | blocked (repro): waits for the radio's calibration and measurement values (transmit stays locked until the calibration set is complete) | — |
| T-A3-64 | skip (repro): needs the pa.detector fixture, not offered on the emulator | — |
| T-A3-65 | skip (repro): needs a simulated calibration set: runs on the reference model | — |
| T-A3-67 | skip (repro): needs the atu.sim fixture, not offered on the emulator | — |
| T-A3-68 | blocked (repro): waits for the radio's calibration and measurement values (transmit stays locked until the calibration set is complete) | — |
| T-A3-76 | fail (ek): in 1000 random band changes the band relays moved in the same step as the key release, before the T/R lines were back at receive | image 8076a607; spec 77b16ffd to 8686ac46 (SEND); bench 99f92c29 |
| T-A3-79 | fail (ek): a drive write failing at the key: no TX_STATE push with unkey reason 5 (fault) | image f2d99291 |
| T-A3-81 | error (ek): a bench fixture call ran over its time limit (the emulator ran slower than real time): not evidence either way | — |

B5 and B11: 36 rows; pass 27: T-B11-01, T-B11-03, T-B11-04, T-B11-05, T-B11-07, T-B11-08, T-B11-09, T-B11-12, T-B5-01, T-B5-02, T-B5-03, T-B5-05, T-B5-06, T-B5-07, T-B5-08, T-B5-09, T-B5-10, T-B5-12, T-B5-13, T-B5-14, T-B5-15, T-B5-18, T-B5-19, T-B5-20, T-B5-22, T-B5-25, T-B5-26.

| Test | dedd9601 (status, build: reason as recorded) | Since (commits that bear on it; the rerun judges) |
|---|---|---|
| T-B11-13 | skip (ek): the per-edge verdict needs PTT edge events this runner's rf.log does not carry | — |
| T-B11-17 | fail (dd): one status packet in 85 marked a receive loss | bench c872817a; spec 4c42f38d (the rates after 0149 (a1)) |
| T-B11-18 | fail (dd): a forced receive overrun skipped 41 packets, rx_lost rose by 40 | bench c872817a; spec 4c42f38d |
| T-B5-11 | blocked (repro): waits for the receive-stream setting P-RX-2 (this build does not offer the DDC0 stream) | — |
| T-B5-16 | skip (ek): needs DDC0 offered (the emulator's DDC0 build); this image does not offer it | — |
| T-B5-17 | skip (ek): needs DDC0 offered (the emulator's DDC0 build); this image does not offer it | — |
| T-B5-21 | blocked (repro): waits for the radio's calibration and measurement values (transmit stays locked until the calibration set is complete) | — |
| T-B5-23 | error (repro): a bench fixture call ran over its time limit (the emulator ran slower than real time): not evidence either way | bench c872817a |
| T-B5-24 | blocked (repro): waits for the radio's calibration and measurement values (transmit stays locked until the calibration set is complete) | — |
