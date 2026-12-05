# Annex P index: every pending value on one page

> **Update 2026-12-05:** ON8ST accepted every proposed decision 0084–0115 as the answer sheet
> recommends (spec/draft bc0335a; (a) throughout, except 0094 (b), 0113 (c), 0114 (b), 0115 (a)),
> and the 14 emulator tests are numbered (T-A3-E01..E09 → T-A3-69..77, T-B10-E01..E05 →
> T-B10-49..53). Where this file calls those decisions or tests "proposed", they are now accepted
> and in force; the proposed Annex P encodings are in Table P-1.

- Status: analysis, 2026-12-01. Changes nothing normative. One row per Annex P id, for the radio days.
  Much of it rests on proposed decisions, named where they apply; nothing proposed is in force.
- Columns:
  - **Kind**: unit, board or "—" (a fact, drill result or build value), as 0094 (b) and its point 6
    give them (proposed);
  - **Encoding**: where its value form is written. Table P-1 is in force; Tables P-2 and P-3 (0095)
    and P-4 (0106) are proposed;
  - **Protocol**: the section of `analysis/measurement-protocols.md`;
  - **ctl**: the g7250ctl command (ctl/main as relayed; "—" where none);
  - **Tests**: the main tests that judge it. Ids above T-A1-101, T-A3-62, T-B8-21, T-B9-06 and
    T-B10-47 are in `applied/all` only (proposed), and E ids are the proposed emulator tests;
  - **Blocked by**: the HIS question (`analysis/his-open-questions-order.md`) or the measurement it
    waits for;
  - **r1.0**: whether r1.0 needs it. "TX" means it is needed for transmit, which r1.0 includes
    (0036), but which r1.0 as built cannot unlock at run time (S2, with ON8ST).
- Freeze rule (Annex P; 0096 and 0102 proposed): groups P-RF, P-PWR, P-SEN (P-SEN-1 to -4 and -6
  under 0096 and 0102), P-TIM, and P-RX-2, P-TX-1, P-ATU-1, P-ANT-1, P-SYS-9. Marked ❄ below.

## 1. Receive and front end

| Id | What | Kind | Encoding | Protocol | ctl | Tests | Blocked by | r1.0 |
|----|------|------|----------|----------|-----|-------|------------|------|
| P-RX-2 ❄ | FPGA configuration frame | unit | Table P-1 (in force) | 1 (capture, T-B6-28) | `measure rx`, `rx1-file` | T-B6-28, -27, -10, -18 to -20, T-B7-04 | HIS-02 (bytes 0 and 9–18, DDC0 word, I/Q order, bus timing F4-Q1): the capture | **yes**: no DDC0 without it |
| P-RX-1 | physical receive paths of the tuning words | — | none | — | — | — | HIS-02 | no (one DDC) |
| P-RF-5 ❄ | RX default state, chain B frame | board | waits for HIS-07 (0106 item 2) | — (HIS, then a receive check) | — | — | HIS-07 (chain B layout, safe frame) | **yes**: without a chain B frame reception may be unavailable |
| P-RF-1 ❄ | filter plan (TX low-pass, RX band-pass per frequency) | board | waits for HIS-07 | — | — | T-A3-27, -28 (needs-radio) | HIS-07 | yes (RX quality; TX state) |
| P-RF-4 ❄ | RX attenuator and preamplifier steps; attenuation during TX | board | waits for HIS-07 | — | — | T-A3-10, -49, -55; T-B8-24 (0101) | HIS-07 | yes (RX; byte 1443 under 0101) |
| P-NET-1 | highest SPI clock to the CH394 | — | none | — | — | — | HIS-14: a throughput run on the radio | no: 384 ksps only |
| P-NET-2 | MAC unique per unit | — | none | — | — | — | HIS-15: two or more units | no |
| P-NET-3 | does the CH394 report the destination address | — | none | — | — | T-B3-32 | HIS-14 | no: the Set IP fallback holds |
| P-SEN-5 | receive level in dBm | unit | Table P-4 (0106 point 5: by frequency range) | — (O6) | `measure rxlevel` | — (part C) | the receive check after P-RX-2 | no: level 2, outside the freeze rule (0096) |

## 2. Transmit: sensors, power, timing

| Id | What | Kind | Encoding | Protocol | ctl | Tests | Blocked by | r1.0 |
|----|------|------|----------|----------|-----|-------|------------|------|
| P-SEN-1 ❄ | detector laws and calibration; detector kind; coupler | unit | Table P-2 (0095) | 2 | `measure supply`, `measure pwr` (2.3–2.5), `sen1-file` | T-A1-102 (0095), T-B9-03 | HIS-11 (*N*, coupler, detector, exciter point O7); the keyed steps (0105) | TX |
| P-SEN-2 ❄ | sensor read rates, response, detection times | board | Table P-4 (0106) | 3 | `measure sen`, scope times typed in | T-A3-66 (0090) | HIS-11 (ADC input points); keyed steps | TX |
| P-SEN-3 ❄ | "RF while not keyed": threshold, `t_blank`, shortest CW gap | unit (or board) | Table P-4 | 4 | per CALIBRATION.md (analyser reading typed, forward words) | T-A3-22, -44 | the leakage step (0105) | TX |
| P-SEN-4 ❄ | PA temperature filter time constant | board | Table P-4 | 3 (step 3) | `measure sen` | T-A3-12 | keyed steps | TX |
| P-SEN-6 ❄ | PA temperature and current conversion (0102, proposed) | unit or board (0094 point 6) | 0102 | — | — | T-B9-07 (0102) | HIS-11; 0102 | TX, if 0102 is accepted |
| P-PWR-1 ❄ | drive to forward power, per band | unit | Table P-4 | 6.2 | `measure pwr` (6.2), `pwr1-file` | T-A3-64 (0085), T-B10-48 (0086), T-A3-E03 | P-PWR-5 first; the drive cap (0105 item 4) | TX |
| P-PWR-2 ❄ | limit values (S1, S2, `P_min`, T1–T4, supply, `P_swr`, `P_temp`, `P_ssb_mean`, 50 MHz) | board | Table P-3 (0095) | 5 | `measure pwr` (dry run now) | T-A1-28, -64, -96 | HIS-12 (PA ratings); keyed steps | TX |
| P-PWR-3 ❄ | margin on the PEP estimate | board | Table P-4 | — (from the P-SEN-1 and 5 data) | — | T-A3-36 | keyed steps | TX |
| P-PWR-4 ❄ | does the PA need faster protection | board | Table P-4 (always 5 bytes) | — | — | — | HIS-12 | TX |
| P-PWR-5 ❄ | safe transmit bias per unit | unit | Table P-4 | 6.1 | `calibration add` per bias step (0112) | T-A1-106 (0112) | HIS-12 (quiescent current); the measurement build (0105, 0112) | TX |
| P-RF-2 ❄ | relay settle time `t_settle` | unit (or board) | Table P-4 | — | — | T-A3-19, T-A3-E08 | HIS-07 (relay parts); a scope on the relay lines | TX |
| P-RF-3 ❄ | RF-gone guard `P_rf_off` or `t_rf_off` | board | Table P-4 | 4 (check 4-a) | — | T-A3-19, -44, T-A3-E08 | HIS-07, HIS-12 | TX |
| P-TIM-1 ❄ | delay from the DUC input to the coupler | board | Table P-4 | — | — | (inside `t_blank`, A3.9a item 6) | HIS-18; a scope | TX |
| P-TIM-2 ❄ | DUC FIFO capacity; underrun time | board | Table P-4 | — | — | T-B10-11, -24, -32 | HIS-18; a measurement on the radio | TX |
| P-TX-1 ❄ | the third tuning word as the transmit word | — | none | — | — | the B10 keying tests | HIS-02 (offset 19) | TX |
| P-ATU-1 ❄ | ATU latches, tune power, tuned states | unit | waits for HIS-08 | — | — | T-B8-23 (0100), T-A3-67 (0103) | HIS-08 | TX (until then the ATU is bypassed) |
| P-ANT-1 ❄ | antenna selection and default | board | waits for HIS-06 | — | — | T-B8-22 (0099) | HIS-06 | TX (until then no antenna select) |

## 3. System facts and drills

| Id | What | Kind | Encoding | Protocol | ctl | Tests | Blocked by | r1.0 |
|----|------|------|----------|----------|-----|-------|------------|------|
| P-SYS-5 | drill F1: the vendor path both ways | — | none | — (drill F1, HIS 90) | — | T-A1-58, -61 | the drill on the radio, ON8ST's go | **yes**: before the first flash |
| P-SYS-1 | pin states from reset to the boot stage | — | none | — | — | the radio check (0093) | HIS-13: board pulls or a scope | TX: before the first key (0093, proposed) |
| P-SYS-9 ❄ | does the persist block survive a reset | — | none | — | — | T-A3-60, T-A1-34 | HIS-13: the radio check | TX |
| P-SYS-2 | do the reset flags name the cause | — | none | — | — | the radio check (each kind of reset) | HIS-13 | no: nothing locks on it |
| P-SYS-10 | does the store read a double-ECC word without a fault | — | none | — (drill F3) | — | T-A1-87 | drill F3, its own go | no |
| P-SYS-7 | independent watchdog start mode | — | none | — | — | — | HIS-13 | no: serviced whenever it may run |
| P-SYS-8 | SEND and TUNER on the main unit | — | none | — | — | — | HIS-09 | no: released, not offered |
| P-SYS-3, -4, -6 | power-up without the controller; the stock panel with a silent Main; idle power draw | — | none | — | — | — | HIS-17 (answered); a radio observation | no |
| P-L2-1 to -3 | level 2 values | — | none | — | — | — | gate G6 | no |

## 4. Reading the page on a radio day

- **First, without RF:** P-RX-2 (1), then P-RF-5 and P-RF-1 from the HIS with a receive check, then
  the supply constant of P-SEN-1 (2.2). P-SYS-9 and P-SYS-2 need no RF either.
- **Then keyed, under the measurement build (0105, proposed):** P-PWR-5 (6.1), P-SEN-3 (4), P-PWR-1
  and P-SEN-1 (6.2, 2.3–2.5) up the drive cap, P-SEN-2 and P-SEN-4 (3), P-PWR-2 (5), with P-RF-2,
  P-RF-3 and P-TIM-1 and -2 from the scope work.
- **Before the first key:** P-SYS-1 (0093). **Before the first flash:** P-SYS-5 (drill F1).
- What goes where once measured: unit values go into the calibration set with `calibration add`.
  Board values and "—" go into Table P-1 by a spec change and into the build (0094 point 6,
  proposed), and never into a set (48).
