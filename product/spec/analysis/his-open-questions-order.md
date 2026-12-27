# The 16 open HIS questions, in the order they block

> **Update 2026-12-05:** ON8ST accepted every proposed decision 0084–0115 as the answer sheet
> recommends (spec/draft bc0335a; (a) throughout, except 0094 (b), 0113 (c), 0114 (b), 0115 (a)),
> and the 14 emulator tests are numbered (T-A3-E01..E09 → T-A3-69..77, T-B10-E01..E05 →
> T-B10-49..53). Where this file calls those decisions or tests "proposed", they are now accepted
> and in force; the proposed Annex P encodings are in Table P-1.

- Status: analysis, 2026-12-01. Changes nothing normative. The 16 questions of
  `open-questions-his.md` that are not fully answered (HIS-01 to -03, -05 to -16 partly answered;
  HIS-21 not answered), sorted by what each blocks, so that the RE side can take them in that order.
  Answered and left out: HIS-04, -17, -18, -19 (with unknowns, covered by drill F1 and P-SYS-5) and
  -20.
- The groups:
  - **r1.0**: blocks r1.0 even without transmit, that is reception or the first flash;
  - **M4**: blocks transmit, which r1.0 includes (design note §6; 0036);
  - **later**: degrades or limits r1.0, or matters only after it.
- "Closes by": the HIS fact or the radio measurement that answers it, with the Annex P entry it sets,
  and the protocol of `analysis/measurement-protocols.md` where there is one.
- Sources: `open-questions-his.md`; spec Annex P (Table P-1, freeze rule, P-RX-2 route); HIS 90 as the
  question entries cite it; `analysis/measurement-protocols.md` (O2, O7); `analysis/r1.0-readiness.md`.

## 1. r1.0: reception

| Order | HIS | What is open | What it blocks | Closes by |
|-------|-----|--------------|----------------|-----------|
| 1 | HIS-02 Number of receivers | which tuning word (offset 1 or 5) is DDC0; I/Q order of the 0x04 samples; meaning and safe values of byte 0 and bytes 9–18 of the 0x01 frame; the FPGA bus timing (set-up, strobe width, read turnaround; F4-Q1) | DDC0 is not offered until P-RX-2 is set (B6.1): no reception at all | the logic-analyser capture of PE0–PE10 on the factory firmware at every rate and two or more frequencies, under the signal-generator rule (HIS 90, F4-Q1 to Q3; Annex P "P-RX-2 route"), then T-B6-28 on the unit (protocol 1). Which physical path each word drives (P-RX-1) and offset 19's transmit role (P-TX-1) can follow later |
| 2 | HIS-07 Filter switching and front end | the chain B word layout: RX band-pass segments, preamplifier and attenuator bits, and a known safe chain B frame; the filter plan per frequency | P-RF-5: with no known chain B frame, chain B stays disabled and reception may be unavailable (Annex P intro, P-RF-5 row); P-RF-1 and P-RF-4 set RX quality | the chain A and B bit meanings from the HIS (HIS 85), confirmed by the same capture with filter, preamplifier and attenuator settings changed (protocol 1.1 step 4 marks those bytes), then a receive check per band |

## 2. M4: transmit (r1.0 includes it)

Ordered by when the radio days need them. The first three gate the measurement protocols
themselves.

| Order | HIS | What is open | What it blocks | Closes by |
|-------|-----|--------------|----------------|-----------|
| 3 | HIS-11 Sensors | *N* (the ADC full-scale divisor); the coupler position (between PA and ATU, or antenna side); peak or mean detector and whether envelope samples reach the firmware; the ADC input point of each detector; a point where exciter power can be measured (O7); read rates and plausibility per sensor | P-SEN-1 to P-SEN-4 (freeze rule). Without *N*, protocol 2 does not start (2.1-N); without the coupler, 2.1-coupler is open | *N*, the coupler, the detector kind and the ADC input points are HIS facts (schematic, HIS 85). The detector kind can also come from the two-tone step (protocol 2.4). Rates and response from protocol 3 |
| 4 | HIS-12 Power control and limits | the PA's ratings: quiescent current, SWR S1 and S2, temperatures T1–T4, `P_swr`, `P_temp`; whether the PA tolerates the Table A3-2 reaction times or needs hardware protection (P-PWR-4); `P_rf_off` | P-PWR-5 (the bias step 6.1 needs the quiescent-current target before any keyed step), P-PWR-2, P-PWR-4, P-RF-3 (freeze rule) | the PA transistor and board ratings (HIS fact, HIS 85); then protocols 6.1 (bias), 5 (P-PWR-2) and 4 (`P_rf_off` check) |
| 5 | HIS-13 Fault and reset behaviour | P-SYS-1: whether the board pulls hold the RF control pins at safe levels from reset to the boot stage; P-SYS-9: whether the persist block (0x2401FF80–0x2401FFFF) survives a reset through the earlier stage; P-SYS-2: whether the reset flags are trustworthy | the first key on the radio (0093, proposed); P-SYS-9 is in the freeze rule | P-SYS-1: the board pulls from the schematic (HIS fact), or a scope on the RF control pins from power-on to the boot stage. P-SYS-9 and P-SYS-2: the radio check of HIS 90 (T-A3-60; a pattern written, a reset, read back) |
| 6 | HIS-10 PTT and TX interlock | whether the controller (or any other path) can key the PA without the main unit's firmware | the safety premise of the arm (A3.1a, 0007): the firmware must be the only path to the PA, or able to block every other one | an HIS fact from the schematic (the PA enable and T/R lines are Main pins, HIS 85); confirmed on the radio with the Main silent and the controller's PTT pressed, into a dummy load, nothing keyed |
| 7 | HIS-07 (TX part) | relay settle time `t_settle`, and whether a relay may be commanded again before it has settled; the RF-gone guard `t_rf_off`; `t_rf_off` + `t_settle` ≤ 97.75 ms (98.75 ms before 0153) | P-RF-2, P-RF-3 (freeze rule); the key latency bound of B10.5 | relay part numbers and datasheet times (HIS fact), then a scope on the relay lines over a band change on the radio |
| 8 | HIS-08 Internal ATU | the latch meanings and safe values (PD13 network or bypass, PG2, PG5); the tune power; where tuned states are kept | P-ATU-1 (freeze rule): until set the ATU stays bypassed, latches unwritten, `ATU_STATE` 5 | the latch bit meanings (HIS fact), confirmed on the radio unkeyed (a relay click per bit, no RF), then a tune cycle under the measurement build |
| 9 | HIS-06 Antenna switching | which bits select ANT1 and ANT2 (most likely PD13 latch bits 4–5) and the safe value after reset | P-ANT-1 (freeze rule): the antenna cannot be selected | the bit meanings (HIS fact), confirmed on the radio unkeyed with a generator on one port and a dummy load on the other: the receive level follows the bit |
| 10 | HIS-21 A hardware TX drop when the MCU stops | whether any hardware path drops the TX path or SEND when the MCU stops driving its pins | no gate. It sizes the two residuals that 0075 leaves to the hardware: a lockup inside the handler, a fault in the first 20 µs | an HIS fact from the schematic (FPGA, PA board); or on the radio, a measurement build that stops while keyed into a dummy load (as drill F3 item 5, but keyed), with a scope on SEND and RF, only with ON8ST's go |

## 3. Later: r1.0 runs without them

| Order | HIS | What is open | What it limits | Closes by |
|-------|-----|--------------|----------------|-----------|
| 11 | HIS-14 Ethernet controller | the highest SPI clock that works on the radio (P-NET-1; 62 MHz by the datasheet, about 17 MHz seen); whether the CH394 reports a datagram's destination address (P-NET-3); the minimum RST# low time (a firmware detail) | 384 ksps is offered only once about 50 MHz is shown; Set IP uses the P-NET-3 fallback | a throughput run on the radio at rising SPI clocks; the CH394 datasheet or a capture for the destination |
| 12 | HIS-15 MAC address | whether the CH394 MAC is unique per unit (P-NET-2); a serial number besides it | the MAC is used as it is; two units with one MAC would collide on one LAN | the MAC read on two or more units, or the vendor's statement |
| 13 | HIS-09 External interfaces | whether and how the firmware drives SEND and TUNER (P-SYS-8) | SEND and TUNER stay released and not offered (record `atu` bit 4, `regmap_groups` bit 7) | the pins from the HIS (HIS 85), then a check unkeyed with a meter on the rear connector |
| 14 | HIS-01 ADC and sample clock | the ADC part, its clock, and whether the ADC peak gives a per-period magnitude | the P2 ADC overload and peak fields stay 0 where not read (Table B9-1 byte 5) | the parts list (HIS fact) |
| 15 | HIS-05 Frequency reference | whether the reference can be calibrated or locked to an external 10 MHz | the P2 "10 MHz PLL locked" bit stays 0 | the VersaClock 6 crystal and inputs (HIS 30), then a frequency check against a counter |
| 16 | HIS-03 Second ADC or TX feedback | whether a second ADC or a TX feedback path exists | no PureSignal or synchronous DDCs, as now | the parts list (HIS fact) |
| 17 | HIS-16 Public sources | the links to the network-reception sources (the HDSDR tutorial, the "Temporarily Offline" video) | citations in `sources.md` only | links from ON8ST or the RE side |
| 18 | HIS-02 (0144 part, added 2026-12-16) | whether the 0x01 frame may be written while armed and not keyed with its transmit bits off: which bits enable transmit, whether the write moves anything toward transmit, any transient, whether the receive part applies without them (`analysis/his-questions-ddc0-frame-while-armed-2026-12-16.md`) | while armed or keyed a DDC0 retune or rate change waits for the safe state (B6.1, reason 16; 0144 (a)): a host that arms for a session loses reception at a VFO move until the disarm | the transmit bits as HIS facts (HIS 80), then on the radio with a test build that arms, ON8ST's go and a dummy load: frames written while armed with those bits off, no forward power, SEND released, the lines of Table A3-6b at rest, the tone at the new frequency or rate |

HIS-07 appears twice, its receive part under r1.0 (2) and its TX timing under M4 (7), and HIS-02
twice, its receive frame under r1.0 (1) and the frame while armed (0144) under later (18), so the
list has 18 rows for 16 questions.

## 4. What the RE side can take first

1. **Before the radio days:** the HIS facts that start the protocols: HIS-11's *N*, coupler and
   detector (3), and HIS-12's PA ratings with the quiescent current (4). Without them the keyed steps
   cannot begin.
2. **On the first radio day, no TX:** the P-RX-2 capture (1) and the chain A and B bit meanings (2),
   then the unkeyed checks of HIS-06 and HIS-08 (8, 9). P-SYS-9 and P-SYS-2 (5) need no RF.
3. **Before the first key:** P-SYS-1 (5) and HIS-10 (6).
4. **During the keyed steps:** HIS-07's TX timing (7) and HIS-21 (10).
5. **Any time:** the "later" group (11–18); 18 needs the radio only once the transmit bits are
   known (1).
