# Coverage audit, M1 to M5

> **Update 2026-12-05:** ON8ST accepted every proposed decision 0084–0115 as the answer sheet
> recommends (spec/draft bc0335a; (a) throughout, except 0094 (b), 0113 (c), 0114 (b), 0115 (a)),
> and the 14 emulator tests are numbered (T-A3-E01..E09 → T-A3-69..77, T-B10-E01..E05 →
> T-B10-49..53). Where this file calls those decisions or tests "proposed", they are now accepted
> and in force; the proposed Annex P encodings are in Table P-1.

- Status: analysis, 2026-12-01. Changes nothing normative. The test ids proposed in section 3
  are proposals. The bench has them (tb/v1.1 5091f73, aef2105), and the spec lists them in Annex X3
  as proposed, not in force.
- Inputs:
  - the spec at spec/draft 4c755ff: every numbered section of parts A and B with a MUST, SHOULD or
    SHALL outside a table (89 sections: M1 26, M2 13, M3 28, M4 8, M5 14), and the 555 test
    rows;
  - the catalogue in the tb tree (`testbench/catalogue/catalogue.json`, from spec/draft 2fc2667),
    for each test's target (host, emulator, needs-radio) and scope. Tests newer than the
    catalogue take their target from their own text.
  - `analysis/m3-evidence.md` and `analysis/m4-evidence.md` for what the emulator judges today:
    `hw.observe`, `hw.trace`, `rf.log` and `key.log`, and a full simulated calibration set.
- Method:
  1. A test covers a section when its text cites the section, or its catalogue `reqs` name it.
  2. 194 tests cite no section at all. I assigned them by reading, against the sections that the
     first pass found uncovered (section 2).
  3. A section is a gap when no v1.0 test covers it ("none"), or when every test that covers it
     has target needs-radio ("radio-only"). Tests scoped after-G6 or not-v1.0 do not count, and
     neither do tests that only proposed decisions add (`applied/all`).
- Milestones by section (design note §6; B1.8 "B1–B6 cover M1"; B6.10 and B10's headings):
  - M1: B1–B4, B6 except B6.10;
  - M2: B5, B6.10, B7–B9;
  - M3: A2, A3, B11;
  - M4: B10;
  - M5: A1.
  The audit chose this split. Where a section serves two milestones (A3.4 limits in M3 and
  M4), it stands under the first.

## 1. Result

| Milestone | Sections with a requirement | Gap: none | Gap: radio-only | Covered only by tests that cite no section |
|-----------|-----------------------------|-----------|-----------------|---------------------------------------------|
| M1 | 26 | 0 | 0 | 16 (B1.7, B2.4, B3.3–B3.7, B4.5, B4.6, B6.3–B6.8, B6.11); B2.2 and B4.10 are on the host (below) |
| M2 | 13 | 0 | 0 | 7 (B5.3, B5.5, B5.6, B6.10, B8.1, B8.2, B9.5) |
| M3 | 28 | 0 | 9 (A3.1a, A3.1b, A3.4, A3.4a, A3.4c, A3.6a, A3.9, A3.9a, A3.9c) | 10 (A2.2, A2.5, A3.7, B11.2–B11.4, B11.7, B11.9, B11.10, B11.14) |
| M4 | 8 | 0 | 5 (B10.3, B10.5, B10.5b, B10.6, B10.10) | 0 |
| M5 | 14 | 0 | 0 | 1 (A1.3) |

Two requirements are on the host, not the radio, and need no radio test: B2.2 ("a host MUST NOT
assume Gigabit throughput") and B4.10 (a host reads `cap_length` and ignores the registers
beyond it). They belong to g7250ctl's and the AetherSDR backend's own tests.

## 2. Sections covered only by tests that cite no section

Not gaps: each is covered by the tests named here. An editorial change could add the section to
each test's text, so that the trace finds the link by itself.

| Section | Covered by |
|---------|------------|
| B1.7 Extensions (no G7250 meaning in reserved bytes) | T-B3-13, T-B6-16 |
| B2.4 Remote endpoint | T-B3-04, T-B6-02, T-B8-08, T-A2-07 |
| B3.3 Discovery reply | T-B3-01 to -05, -10 to -14 |
| B3.4 Status byte | T-B3-06, -07, -08, -22, -24 |
| B3.5 Version encoding | T-B3-11, -12, -30 |
| B3.6 MAC address | T-B3-09 |
| B3.7 Endian modes, byte 22 | T-B3-16, -17 |
| B4.5 Request-only packet | T-B4-04, -13 |
| B4.6 Read-only | T-B4-06 |
| B6.3 Samples and format | T-B6-03, -12 |
| B6.4 Samples per packet | T-B6-04 |
| B6.5 DDC-specific packet | T-B6-13, -15, -16 |
| B6.6 Time stamp | T-B6-20 |
| B6.7 Sample rates | T-B6-08, -09, -10, -15 |
| B6.8 Receive frequency | T-B6-11, T-B11-07 |
| B6.11 Microphone data | T-B6-23 |
| B5.3 Run | T-B5-08, -11, T-B6-01 |
| B5.5 Owner | T-B5-03, -05, T-B8-06 |
| B5.6 Watchdog | T-B5-01, -02, -06, -07, -10 |
| B6.10 Wideband data | T-B6-21, -22 |
| B8.1 Port and packets | T-B8-07, -08 |
| B8.2 Sending | T-B8-01, -04 |
| B9.5 G7250 telemetry registers | T-B9-04, -05, -06 |
| A2.2 Owner identity | T-B5-05, T-A2-07 |
| A2.5 Active level | T-A2-01, -05 (v1.0; the rest after G6) |
| A3.7 Other TX paths | T-A3-58 (emulator) |
| B11.2 Requests not offered | T-B6-10, -18 to -22 |
| B11.3 Malformed and short packets | T-B11-01, -02 |
| B11.4 Port 1024 commands | T-B11-03, T-B3-20 |
| B11.7 Overruns | T-B11-05, -06 |
| B11.9 Packets to closed ports | T-B11-08 |
| B11.10 Stale sessions | T-B11-09 |
| B11.14 Rate limits | T-B3-31, T-B4-14, T-B8-11, T-A1-26, T-A1-42 |
| A1.3 Port number | T-A1-11 |

## 3. Gaps: requirements with radio-only tests

Each test named here has catalogue target needs-radio. It runs on the reference model with
simulated Annex P values (`analysis/m4-evidence.md`), but nothing judges these sections on the
emulator, so the firmware image itself is not shown against them before the radio. The
proposed tests (ids `T-<chapter>-E<nn>`, emulator counterparts) run on the emulator with a full
simulated calibration set, as T-B10-33 and T-B10-43 to -46 already do. They judge pins, relay
order, DAC codes and register answers, never RF.

| Section | Radio-only tests now | Proposed | What it judges on the emulator | Needs |
|---------|----------------------|----------|--------------------------------|-------|
| A3.1a Key rule (M3) | T-A3-16, -35, -48, T-B10-40 | T-A3-E01 | SEND and the T/R relay (`hw.observe`) move only on an allowed request under a valid arm: no SEND for a PTT edge without arm, before confirmation, or with DUC0 outside the ranges in force | simulated set |
| A3.1b RF-path state for the TX frequency (M3) | T-A3-27, -28 | T-A3-E02 | unkeyed, the band relays in `rf.log` follow the DDC0 frequency; at a PTT edge on another `tx_band` entry, the relays switch and settle before SEND (`rf.log` and `hw.observe` timestamps) | simulated set |
| A3.4 Limits (M3) | T-A3-37 | T-A3-E03 | at each key, the drive DAC code (`hw.trace` pa_dac) is no higher than the one P-PWR-1 maps the limit in force to; a lower `LIMIT_FWD_POWER` gives a lower code at the next key (0085, proposed) | simulated set; 0085 |
| A3.4a Fold-back caps (M3) | T-A3-11 | T-A3-E04 | a simulated reverse-power or PA-temperature word above S1 or T2 lowers pa_dac to the code for `P_swr` or `P_temp`, and the cap lifts with the hysteresis | a sensor input fixture on the emulator (O1 below) |
| A3.4c Forward power measurement (M3) | T-A3-32, -33, -39, -40, -41, T-B10-06 | T-A3-E05 | a simulated forward-power word above *L* gives `REDUCE`, then `UNKEY` (SEND released) within the reaction times of Table A3-2, read from `hw.observe` timestamps | sensor input fixture (O1) |
| A3.6a TX settings at session end and takeover (M3) | T-A2-14 | T-A3-E06 | after a session end and after a takeover, the values of Table A3-4 are in force: General byte 58 bit 0 reads cleared (no SEND for the new owner's PTT edge until it sets it again), `TX_MODE_CLASS` 0, `KEYED_TIMEOUT` 500 ms | simulated set |
| A3.9 Changes while keyed (M3) | T-A3-08, -09, -10, -25 | T-A3-E07 | keyed, a DUC0 retune to another `tx_band` entry releases SEND before any relay moves (`rf.log` after `hw.observe`), with `TX_STATE` reason 6; an Alex word or attenuator change while keyed writes no relay, during the transmission or after it | simulated set |
| A3.9a Relay switching sequence (M3) | T-A3-19, -29, -30, -35, -44 to -46, -49, -52 to -54, -56, -57 | T-A3-E08 | over a band change: SEND released, then `t_rf_off` (P-RF-3, simulated), then relays, then `t_settle` (P-RF-2, simulated), then SEND; no relay write while SEND is asserted, over 1000 random retunes | simulated set |
| A3.9c TX mode class under a transmission (M3) | T-B10-27 | T-A3-E09 | a `TX_MODE_CLASS` write with another value while keyed releases SEND, with `TX_STATE` reason 10, before the class reads back changed; a write of the value in force changes nothing | simulated set |
| B10.3 TX mode class (M4) | T-B10-06 (arm half) | T-B10-E01 | an arm without `TX_MODE_CLASS` is rejected with `NO_MODE_CLASS`, and no SEND follows a PTT edge (register answers, `hw.observe`) | simulated set |
| B10.5 Keyed timeout and TX IQ underrun (M4) | T-A3-51, T-B10-32, -40 | T-B10-E02 | keyed with no High Priority packet, SEND is released at `KEYED_TIMEOUT` (500 ms, then a written 100 ms) within the tolerance of B10.5, and the arm is kept; with DUC I&Q stopped, SEND is released after the underrun time, within the bounds of B10.5 | simulated set; P-TIM-2 simulated |
| B10.5b Break-in and CW with PTT (M4) | T-B10-34, -35, -36, -39 | T-B10-E03 | with CW and break-in, the T/R relay and SEND follow `key.log`: they assert before the first element, are held through the hang delay, and are released after it; with break-in clear, a PTT edge keys | simulated set; `key.log` |
| B10.6 DUC-specific packet (M4) | T-B10-10, -38 | T-B10-E04 | a DUC rate other than 192 ksps or bits other than 24 refuse TX IQ with the reason of B10.6, and no SEND follows a PTT edge | simulated set |
| B10.10 PA enable while keyed (M4) | T-B10-25 | T-B10-E05 | clearing General byte 58 bit 0 while keyed releases SEND (`TX_STATE` reason 7, arm kept); setting it again asserts nothing until a new 0→1 request | simulated set |

## 4. Open points

- **O1 — Sensor inputs on the emulator.** T-A3-E04 and T-A3-E05 need the emulator to feed chosen
  raw words to the sensor ADC inputs, as the reference model's `sensor.set` does. Whether the
  emulator offers that is emu's to say; without it, these two sections stay judged on the
  reference model only, and the radio drill of 0109 item 2 covers them.
- **O2 — Simulated set on the emulator.** Every proposal needs the emulator TX-unlocked on a
  simulated calibration set in the proposed encodings (0095, 0106), as its key.log tests already
  are. If those encodings change, the proposals do not.
- **O3 — Citations.** Section 2's tests could cite their sections. That is an editorial change
  to the test rows, offered as one commit if wanted.
