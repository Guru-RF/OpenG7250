# The first radio days: what each step must produce and what it unlocks (PLAN 18 prep)

- Status: analysis, 2026-12-06; the reserved radio bench and its bench condition added 2026-12-26
  (section 2, ON8ST); B6a added 2026-12-08 (fw-m2's review of the F1 image); brought up to ctl's dry check of 2026-12-08 (ctl/main 5fdd8ad
  against spec/draft 4211d99). A checklist from the spec's side; it changes nothing normative.
  It covers every Annex P value and every HIS radio check the first radio days must produce,
  in the order ctl's RUNBOOK runs them. For each step it names what the step produces and what
  that unlocks: test ids, decisions and gates. Where the RUNBOOK and the spec's side differ, or
  a check has no step yet, section 4 says so.
- Sources:
  - the spec at spec/draft 7010185: Annex P (freeze rule, Table P-1, "Measurement build"),
    A1.12, B6.1, B10.2, Annex X3;
  - decisions 0093, 0094, 0105, 0109, 0112, 0113, 0116, 0122–0125;
  - `analysis/measurement-protocols.md`: 0.1, 0.2, 0.7 and sections 1–7;
  - `analysis/m4-test-needs.md`: the R-gates of section 1, and section 6;
  - `analysis/his-questions-transmit-2026-11-30.md`: the HIS 85 radio checks;
  - the cleared HIS at his 13c95b3: HIS 90 "Open points that need the real radio" and its F1
    order, HIS 85 "Open", HIS 80 "Open".
- The RUNBOOK: g7250ctl's `RUNBOOK.md` on ctl/main 5fdd8ad, "The radio day, end to end", and
  the commands and options of g7250ctl at that commit, as ctl's dry check of this checklist
  reported them (2026-12-08; every command and option named here exists there). The order and
  the command lines here are ctl's text, not this session's reading of the file.

## 1. Before the first radio day (outside the RUNBOOK)

The RUNBOOK leaves out the first install. These items come before it, in HIS 90's order. Every
step runs in RX, with a dummy load on both ANT1 and ANT2.

| # | Check (HIS 90) | Produces | Unlocks |
|---|----------------|----------|---------|
| B1 | Board photos: SWD pads, part marking (F1-Q1), SMPS/LDO pins (F1-Q3), the HSE part (D1), the CH394 package marking (F2-Q1 to Q5) | facts for F1 and for the HIS | the F1 steps; HIS 40 |
| B2 | Power off: continuity and resistance on PD13, PG2, PG5 (F1-Q5), PC13 (F2-Q4) and PH6 (PTT) | board pulls on the ATU strobes and INT# | part of P-SYS-1, the pin states between reset and the boot stage's GPIO init; P-ATU-1's safe strobe state |
| B3 | Observation T0-P2: the main unit powered with the CTRL cable disconnected (HIS-17) | P-SYS-3 | none in r1.0 (part A scope, 0029) |
| B4 | F1 steps 1–3: SWD, the option bytes read only, the flash backup if RDP is 0 | P-SYS-7 (IWDG1_SW), F1-Q1 (DEV_ID), F1-Q6 (TCM/AXI) | F1 step 4 |
| B5 | **Drill F1** (step 4): the vendor bootloader starts a test image, then the vendor path puts stock back (HIS-19); no write to the vendor bootloader or the option bytes, the EEPROM read only (ON8ST, 2026-12-26) | P-SYS-5 | the first flash of this firmware (ON8ST's go); the A1.8a item 3 gate |
| B6 | After F1, with the test image reporting on USART1: the state the vendor bootloader leaves (F1-Q4) | facts for the boot stage | P-SYS-1, P-SYS-2 |
| B6a | **The entry clock (F1-Q4).** The F1 test image reports `RCC_CR` and `RCC_CFGR` as found at entry from the vendor bootloader. Turn them into the entry clock: the system clock source (HSI, CSI, HSE or the PLL) and, for HSI, its divider; then compare it with the 64 MHz HSI as at reset that fw's time bounds assume (the safe state 18.3 µs and the fault path 19.0 µs, against the 20 µs of A3.6 and T-A3-62). **If the entry clock is lower, stop:** fw recomputes the bounds at the reported clock (or sets the clock first in the boot stage), and the first install waits for that | the entry clock, a fact for the HIS (HIS 10 F1-Q4), to the RE side through the gate | the first install of this firmware (B5's gate); the 20 µs bound of A3.6 on the radio |
| B7 | The product image's first run, after F1 and the first flash: the CH394 CHIPV it prints on its debug port (F2-Q2; on a second unit too). The F1 test image stays minimal (HIS 90 step 4) | a hardware fact for the HIS, to the RE side through the gate | — (no spec value; F2-Q2 in the HIS) |

## 2. The radio day, in the RUNBOOK's order

**The reserved bench (ON8ST, 2026-12-26; protocols 0.2a).** No antenna; RF port 1 through a
Nissei DG-503 SWR and power meter (1.6 to 60 MHz, 0 to 200 W, ±5 %, in line continuously) and a 60 dB attenuator (50 Ω,
100 W) into a HackRF on a host's USB; RF port 2 into a 100 W dummy load;
Ethernet. While the radio is in this set-up it may transmit whenever a step needs it without a
separate go, at the least power the measurement strictly needs: up to 100 W only for steps that
depend on high power (protocols 0.2a: 5's RF-gone decay, 8, 10's temperature, under-voltage and
50 MHz steps), every other step at limited power. This replaces "ON8ST's go" for keying (1a, E-GO)
while the set-up holds; a changed set-up (an antenna, another load, the attenuator out) brings
back the old rule, TX only after measured values and an explicit go, and the mismatched-load
steps (2.5, and S1, S2, `P_min` of 10) are such a change. Never above 100 W. Nothing is connected
to the rear SEND contact until P-SYS-8 names SEND's line: [HIS] HIS 85 has SEND as likely one of
the three T/R lines (a hypothesis), so a key inside the settle and a key given up there would
pulse the SEND contact with no RF behind it, harmless with nothing connected, but an external
amplifier would switch for a key that never comes (A3.9a item 4; the gate, 2026-12-28). Stock firmware stays
reinstallable: no write to the vendor bootloader or the option bytes, the EEPROM read only.
Decisions stay in force: 0093 before the first key, 0105's caps, limits and bench conditions; on
this bench the HackRF reading through the 60 dB attenuator replaces the external wattmeter, also
for absolute power, without a separate calibration (ON8ST, 2026-12-26; protocols 0.2a, 0105).
Before any step above 5 W, the DG-503's one-time comparison: per band (for example 3.5, 7, 14,
28, 50 MHz) and level (for example 5, 25, 100 W; 100 W only as a high-power check, the cap raised
only as 0105 allows) the DG-503 reading, read by ON8ST, beside the HackRF reading, the offset in dB
recorded. The DG-503 is the reference: the HackRF readings get the recorded correction, the
uncertainty the manual's ±5 % flat, read by the spec conservatively as ±5 % between 14 and 50 MHz
near high power (the calibration points and the 28.5 MHz, 100 W alignment), larger and not stated
below 14 MHz and at low power; more than 3 dB apart stops the step and is a question (protocols
0.2a; ON8ST, 2026-12-26). The DG-503 may stay in line during the leakage rewiring, switched off for the readings of set-up
(a), or each band read with it on and off and the off reading used, or taken out for (a)
(gate review 346 N3).
Step 5's leakage (protocols 4 step 1, −90 dBm) is read once, unkeyed, with the HackRF directly
at each port without the attenuator, run by the host, ON8ST rewiring on its call; before each
such rewiring the measurement build runs, no session is open, `tx` bit 4 = 0, nothing is armed,
no measurement flag is set, the safe state is confirmed, the CTRL cable is off (or the head off)
with nothing on the rear PTT, KEY and SEND/ACC contacts and the host's PTT fixtures off, and the
HackRF's bias tee is off; while it lasts nothing keys, no `RF_PATH_TEST` is sent and the bench
condition does not apply (`analysis/operator-instruction-p-sen-3-leakage.md`); that unkeyed reading counts as step 1's
leakage and P-SEN-3 is set from it as written (ON8ST, 2026-12-26, choice (A)); step 10's −43 dBc harmonic runs on the HackRF
after the sanity check of protocols 0.2a. fw's E-GO assert goes in its own reviewed commit
(agreed, 2026-12-26).

**The release images of fw/v2-m4 040ac513** (the gate, 2026-12-29, relayed by the openg7250
session; gate review 539 F1). Cleared for a non-keying install on the radio bench only once
fw-m4's host pin that `FactsPending` refuses every key path (PTT, the network key, CWX,
`ATU_TUNE`) before any output moves is gate-reviewed; the gate's review of that pin then clears
them. Until then they are not installed on the radio. Once cleared, only for receive and management, no
keyed step and no step that needs a measurement build, also on the reserved bench, whose bench
condition does not open keying for them; the keying stop stands (`analysis/r1.0-pr-checklist.md`
section 5) and CW is out of any keying go until the DUC CW ramp is designed (the gate's view;
`analysis/r1.0-pr-checklist.md` section 5, "The DUC CW ramp"). Right after the install, before any other step, a bench
check that every key path gives nothing, the DG-503 and the HackRF in line as on the reserved
bench, nothing on the rear PTT, KEY, SEND and TUNER contacts: unarmed and then armed, a PTT 0→1
edge (High Priority byte 4 bit [1]) with DUC I&Q and without; a CWX paddle edge (byte 5 bit [0]
with bit [1] or [2]) with break-in set, and with break-in clear inside a PTT; `ATU_TUNE`. Each
must give no forward power on the DG-503 or the HackRF, no T/R or band relay click, no SEND (if
probed, only with the passive probe of 1 MΩ or more of 0.7 step 6), `TX_STATE` bit 0 at 0 and TX
source 0 throughout. A path that gives anything stops the day: a finding for fw-m4 and the gate.
These images give no evidence for a keyed step or a keyed row.

The whole session: RX, with dummy loads on both ports. A HackRF SDR behind a 60 dB attenuator
always counts as a dummy load with a receiver connected (ON8ST, 2026-12-06; protocols 0.2 and
0.3: the attenuator rated as the dummy load would be). The one exception is the generator port
of steps 2 and 2a, through its attenuator (the HIS 90 signal-generator rule). There is no PTT,
key or CAT transmit outside the keyed stage. `net-check` must say a P2 session can open (B11.15).

| Step | What (protocol) | Produces (Annex P / HIS) | Must hold first | Unlocks |
|------|-----------------|--------------------------|-----------------|---------|
| 0 | Preflight, `info`, `logs`, the starting set saved | the unit's state at the start; the MAC (F2-Q3; `info`, on a second unit too). The CH394 CHIPV (F2-Q2) is not read here: no command shows it; it is read in B7 (4.4) | B5 and the day's build flashed | P-NET-2, the MAC uniqueness on two units (0117's fallback stays in force either way) |
| 0a | First power-up check (`check`) | the safe state after the start; `tx` bit 4 = 0 | — | — |
| 1 | P-RX-2 capture on the factory firmware (1.1; HIS-02, F4-Q1 to Q5); out of the RUNBOOK's scope | the frame bytes and the bus timing | logic-analyser probes passive; the signal-generator rule | step 2 |
| 1a | Capture including transmit on the factory firmware (protocols 1.4; HIS 90 HIS-02; ON8ST's go, 2026-12-06, on the reserved bench the bench condition): keyed through the controller, its lowest power, into a dummy load | hardware facts only, to the RE side for the HIS through the gate: the transmit enable bits and the offset-19 word (P-TX-1), which T/R line is SEND, the chain B TX bits, PA10's effect | step 1's probes; 0.2's bench rules | once in the cleared HIS: E-PINS and P-TX-1, so the measurement build can key (with 3b); the freeze rule's P-TX-1 |
| 2 | P-RX-2 confirmation (1.2, 1.3) | **P-RX-2** (unit), the data file | step 1 | DDC0 offered (B6.1; 0042, 0060); T-B6-28 on the radio; T-B3-15's frequency on the air; M1's receive tests on the radio where their text names it |
| 2a | DDC0 rate and receive level (T-B6-08) | P-SEN-5 per frequency range (ctl's form, O6) | P-RX-2 | T-B6-08 per offered rate; P-SEN-5 for level 2 only (not in the freeze rule) |
| 3 | P-SEN-1 supply constant *c* (2.2) | the supply part of **P-SEN-1** (the file is completed in step 11) | — | the supply readings (`SENSOR_VALID` for supply once the set holds P-SEN-1) |
| 3a | Dry run of the keyed steps (no key) | the bench sequence checked | — | — |
| 3b | **Unkeyed RF-path checks (0.7)** with `RF_PATH_TEST` 0x0071 (0125): the filter check per bit, the settle check, the data file | the TX low-pass filter bit per band (0.7-1), the relay settle times (0.7-2), the provisional **P-RF-1 to P-RF-3** of the measurement build (0123) | measurement build, flag cleared, no P2 session; nothing on the rear TUNER and ALC contacts, and on SEND only the passive probe of 1 MΩ or more of 0.7 step 6 (`measure rfpath --step send`; 0127) | fw builds the values in and the build is flashed again. That build keys on the radio (0123); a band with no confirmed bit stays not keyable. The T-B10 measurement-build route on the radio (`analysis/m4-test-needs.md` section 6). **Gate: no keyed step before this one** |
| 3c | **The keying build** (RUNBOOK step 3c, with `preflight --flash-before` and `--flash-after`; protocols 0.1 "Builds and flashes"): fw builds 3b's values and the HIS pin facts (E-PINS, P-TX-1, from 1a through the cleared HIS) into one measurement build, flashed; one build if the HIS is in before 3b's reflash | a measurement build that can key | 3b passed; E-PINS and P-TX-1 in the cleared HIS | step 4, with the gates below. Without it the 3b build keys nothing (`safety::keyseq`) |
| — | Before the first key (RUNBOOK step 3c names these before step 4; 4.2) | P-SYS-1 shown or mitigated (0093); ON8ST's go for keying (E-GO), on the reserved bench the bench condition (ON8ST, 2026-12-26; fw's assert goes in its own reviewed commit); the HIS pin facts (E-PINS) | B2, B6; 4.3 | step 4 |
| 4 | P-PWR-5 bias (6.1), keyed, zero DUC I&Q (0124), keyed by `measure pwr --key --measurement --amplitude 0 --section 6.1 --key-ms 2000`, with one `--drive` at the cap (2 s keys; not tb's bench); logged with `measure pwr5-file` | **P-PWR-5** (unit); written between keyed steps with `calibration add` (0112) | the 5 W cap; 0.2's bench rules | the bias in the measurement build (0112); then every keyed step with RF |
| 5 | P-SEN-3 leakage (4), keyed, zero DUC I&Q, keyed by `measure pwr --key --measurement --amplitude 0 --section 4.1` (up to 10 s per key; not tb's bench); logged with `sensors-log`, `sen3-file` and `rf3-file` (P-RF-3, mode 0) | **P-SEN-3** (threshold, `t_blank`) | P-PWR-5; at or below the build's `P_rf_off` in mode 0 (0119) | the "RF while not keyed" check with a real threshold (A3.9a item 6) |
| 6 | P-PWR-1 and P-SEN-1 up to 5 W (6.2, 2.3) | **P-PWR-1** to 5 W; the forward-power law of **P-SEN-1** | P-PWR-5 | the power readings (0097); the drive cap from P-PWR-1 (0085). No test checks the drive mapping on the radio (4.4) |
| 7 | Detector kind and reverse power (2.4 two-tone with DUC I&Q, 0124; 2.5 into 25 Ω and 100 Ω) | the detector kind and the reverse law of **P-SEN-1** | step 6 | SWR from real readings (A3.4c) |
| 8 | P-PWR-1 and P-SEN-1 to the band maximum (6.2, 2.3), the cap raised between sessions | **P-PWR-1** complete (per band or one mapping) | step 6 at each lower cap; the wattmeter read at each cap | the full drive mapping; the cap of 0105 item 4 lifted step by step |
| 9 | P-SEN-2 (3): 3.1 unkeyed in a session, 3.2–3.4 keyed; logged with `sensors-log` and `sen2-file` | **P-SEN-2** (board: a spec change, 0094 (b)) | P-SEN-1 | the reaction times of Table A3-2 confirmed |
| 10 | P-PWR-2 (5), keyed, including the under-voltage sweep; logged with `pwr2-file` | **P-PWR-2** (board: a spec change) | P-SEN-1, P-SEN-6 (O4); the 50 MHz step under the flag's cap (0128) | the built-in limits; the 50 MHz entry (0079, 0087); T-A1-28 |
| 11 | Data files: P-SEN-1, P-PWR-1, P-SEN-2 and P-SEN-3 completed; with those the day has written P-RX-2 (`rx1-file`, step 2), the RF-path file (`measure rfpath --step record`, 3b), P-PWR-5 (`pwr5-file`, 4), P-RF-3 in mode 0 (`rf3-file`, 5) and P-PWR-2 (`pwr2-file`, 10) | the files for the set and for the spec changes | steps 2–10 | `SET_CALIBRATION` of the unit values; the spec changes for the board values |
| 12 | Check and pack (`measure check`, `report day`) | the day's record | — | — |

**What a complete day gives.** `tx` bit 4 = 1 needs three things (A1.12 item 3):
- every unit value of the freeze rule held by the stored set: P-RX-2, P-SEN-1, P-SEN-3, P-SEN-6,
  P-PWR-1, P-PWR-5 and P-RF-2;
- every board value built into a release build;
- the board values come from the checks in section 3 and from spec changes.

Only then does tb's stage 4 run: the keyed T-B10 tests on a release build, as M4's evidence
(0109).

## 3. HIS radio checks with no RUNBOOK step yet

Each check below is named in the cleared HIS or in `analysis/his-questions-transmit-2026-11-30.md`,
or (the last row) asked by a gate review. Each produces a value of the freeze rule, or a fact the
keying needs.

| Check | Source | Produces | Needed for | Where it fits |
|-------|--------|----------|------------|---------------|
| A capture on the factory firmware **including transmit**: the third tuning word and the transmit enable bits in byte 0 | HIS 90 HIS-02; HIS 80 "Open" | **P-TX-1**, P-RX-1, the transmit enable (E-PINS) | any key of this firmware, the measurement build's included; the freeze rule | **Placed: step 1a** (ON8ST's go, 2026-12-06; on the reserved bench the bench condition, section 2). |
| The rear SEND contact, PF4 and chain A bit 7 (updated 2026-12-25 for A3.6 after Table A3-6b) | HIS 85 "Open"; question 1 | (a) which of PC7, PF6, PH11 is the rear SEND (E-PINS; P-SYS-8); (b) PF4's function; (c) whether chain A bit 7 drives a T/R relay or the PA enable. Hardware facts for the HIS; the product side takes them from the cleared HIS | fw's key sequence (`safety::keyseq` refuses to key without SEND); A3.9a's order among the T/R lines and at the key, judged only once P-SYS-8 names SEND's line (A3.6); until then all three count as SEND at the unkey | **Step 1a** (factory firmware keyed through the controller, lowest power, dummy load, under the bench condition of section 2; protocols 1.4): logic-analyser probes, passive, on PF4, PF6, PC7, PH11, chain A's frames and PA10, and a high-impedance probe on the rear SEND contact, all on one time base over a key and an unkey. (a) is settled if exactly one of PC7, PF6, PH11 changes level with the SEND contact at both edges and the others do not; if two or more change at the same instant, step 1a does not settle (a). (b) and (c) are recorded as the edge order of PF4 and of bit 7 against the T/R lines, the relay clicks and forward power. Of step 1a only (a), one line following the SEND contact at both edges, is a hardware fact; (b) and (c) read from the factory firmware's edge order are its chosen sequence: the order and the times stay on the RE side, a function read from them is at most PROBABLE, and the order never reaches A3.9a (gate review 301 N1). **Step 3b** (protocols 0.7 step 6, 0127): T/R state 1 sets all four T/R lines together, so step 6 shows SEND's levels in receive and transmit but cannot tell which line moves it; (c) unkeyed: frame `0x80` with T/R state 0 (bit 7 alone, T/R lines at their receive levels, PA DAC in reset, so no RF), with step 1's receive-path signal (a low-level generator through the receive path): frame `0x80` is this project's own test state, so it gives (c) as a hardware fact: a drop of that signal or a click on the antenna path shows a T/R relay; no change: not shown to be a T/R relay, and the PA enable not shown either (gate review 301 N2). If (a) or (b) is not settled by these, a test state that moves one T/R line at a time is needed: not in `RF_PATH_TEST` today (0125, 0127), so a proposed decision for ON8ST (section 4.3 point 5). |
| PA10 raised with a TX filter selected and bit 7 set | HIS 85; question 3 | whether PA10 drops all of chain A | Table A3-6b row PA10; whether PA10 may toggle at every key | Step 1a (when PA10 changes in the factory firmware's key and unkey); the relay half also in 3b, at the end of a test state. |
| The bias settle time; whether releasing PB14 adds to it | HIS 85; question 2 | the bias settle time in the key latency (0088 (a); B10.5's 97.75 ms check, 0153) | the key latency budget | In step 4, with a scope on drain current and bias voltage against the T/R edges. |
| The ATU latch bits (PD13, PG2, PG5): meanings and safe values, by relay clicks per bit, then a tune cycle | HIS 85 "Open"; HIS-08; 0122 | **P-ATU-1** (board) and **P-ANT-1** (PD13 bits 4–5, board) | the freeze rule; the ATU T-B10 tests that need P-ATU-1 in the build (-14, -22, -23, -28, -30, -31, -47; `analysis/m4-test-needs.md` section 6) | In 3b, protocols 0.7 step 5: `RF_PATH_TEST` of 5 bytes (0127, accepted), after checks 1–3; then the power removed before any keyed step. Facts to the HIS; P-ATU-1, P-ANT-1 by a spec change from the cleared HIS. |
| Chain B bit meanings: RX band-pass, preamplifier, attenuator | HIS 85 SPI1 (MEDIUM to HYPOTHESIS) | **P-RF-4**, **P-RF-5**, the RX half of **P-RF-1** (board) | the freeze rule; DDC0 at full quality (B6) | No step; a HIS 90 row is asked of the RE side (4.3). |
| AXI SRAM over a reset without power loss | HIS 90 | **P-SYS-9** | the freeze rule; T-A3-60, T-A1-34 | After F1, on this firmware: a software reset and a watchdog reset. |
| The reset flags, per kind of reset | spec P-SYS-2 (HIS-13, HIS-18) | **P-SYS-2** | the start entry's reset cause (A1.7); M3's radio check (0092) | With P-SYS-9. |
| Drill F3, the double ECC error in the store | spec P-SYS-10 (0076) | **P-SYS-10** | the "no fault and no reset" on a double ECC error that T-A1-87's emulator run cannot prove (0076); T-A1-87 itself stays an emulator test, since a drill's test build is not a conformance run (0076 point 2) | After F1, on a test build, with ON8ST's own go for the drill (0076). |
| The CH394 destination-address test (F2-Q5) | HIS 90 | **P-NET-3** | T-B3-32; Set IP's treatment (B3.9) | Step 0 or 2a, with a second host. |
| The highest SPI clock to the CH394 that works | spec P-NET-1 | **P-NET-1** | 384 ksps (B6) | A throughput run after step 2a. |
| The PA temperature and current sensor conversion | spec P-SEN-6 (0102) | **P-SEN-6** (a unit value in the rule) | the freeze rule; the T1–T4 limits (O4) | No protocol in `measurement-protocols.md`. Its readings could come with steps 4–8 (`GET_SENSORS_RAW`, 0098). |
| P-SEN-4, P-PWR-3, P-PWR-4, P-TIM-1, P-TIM-2 | Table P-1 (HIS-11, HIS-12, HIS-18) | board values of the rule | the freeze rule | No protocol yet. Some wait on HIS answers (O2). |
| The keyed timeout's worst trial on the radio: T-A3-81 (a) again, with the radio's slower steps | gate review 358 N2: fw's upper bound for the keyed timeout rests on an assumed longest tick gap of 5 ms, and the emulator's times are a floor for the radio (0149) | the latest RF off after the owner's last High Priority packet's arrival, against `KEYED_TIMEOUT` + 10 ms (B10.5), at 500 ms and at a written 100 ms, beside a DUC stream, the stop at a random phase; RF off read on the bench against the last packet on the wire, on one time base named in the file, for example a scope with the RF detector at the load and a host output toggled at the last send, or the HackRF and the packet capture on one host clock with their offset measured once; the time base's uncertainty logged, and a trial within that uncertainty of the bound judged with it (a trial that could be late counts as late) (gate review 360 N1); `TX_STATE` unkey reason 2 and the arm kept; with them, at each unkey, the time from `t_rf_off` to RF gone being judged plus the step from RF gone to the relay command, against `t_step` = 1 ms (A3.9a item 3; 0153; gate review 371 N2) | whether B10.5's tolerance holds on the radio, not only on the emulator; a late trial is a firmware finding before r1.0's radio sign-off | No step yet: a keyed step at limited power within the 5 W cap under the bench condition, after step 6 (the measurement build keying, its stream running); the number of trials as the radio day allows, the latest judged, not the mean. |
| KH1: does PB14 low end RF, and does a processor reset alone clear the FPGA's transmit enable | [HIS] HIS 90 row KH1 (his/next 458f9882); 0147 "What this rests on"; A3.6 "Stall while keyed" and A3.9a item 1c, which describe the step to VrefL as the PA DAC at VrefL, never as RF off; gate review 482 N1 | (a) RF at the load while keyed at limited power, then PB14 driven low with the FPGA's transmit enable still set: whether RF ends and how fast; (b) a processor reset alone with the transmit enable set (no RF-off write first): whether RF ends at the reset or stays until the start's ordered safe state writes the FPGA frame; RF read at the load each time (the HackRF through the 60 dB attenuator and the DG-503, protocols 0.2a), on one time base with the command, its uncertainty logged. Hardware facts for the HIS: the readings go into HIS 90 (KH1) and HIS 85 through the gate; the product side takes them from the cleared HIS, and 0147 and A3.9a item 1c take only what is cleared (gate review 484 N1) | the radio half of T-A3-82, which runs on the emulator: with it, nothing of T-A3-82 is lost by its move there; and whether A3.9a item 1c's RF gone may count from the bias at 0 and PB14 low (0147) | No step yet: a keyed step within the 5 W cap under the bench condition, after step 6, on a test build that can drive PB14 low and reset the processor while keyed (never a release; such a build needs its own gate review and ON8ST's go); the stop rules of protocols 0.2a hold, and RF still present after (b) is ended by ON8ST at the supply. |

## 3a. Build status of what the radio day uses (kept current)

As the sessions report it; "—" means nothing reported yet. Commits are on each session's own
branch, local until openg7250 has pushed them. Updated 2026-12-06; the ctl column 2026-12-08
(ctl's dry check: every ctl entry is on ctl/main 5fdd8ad).

| Item | fw (measurement build) | ctl (g7250ctl, RUNBOOK) | tb (model, tests) |
|------|------------------------|-------------------------|-------------------|
| 0123 provisional RF-path values | a485738 | `measure rfpath --step record` (data file, c7e48e4) | — |
| 0124 DUC I&Q under the flag | 9ce6e90, a47a4d0 | — | — |
| 0125 `RF_PATH_TEST`, 2-byte form | host half 2b3eb3d (pushed); board half 65b86d0a (HIS 85 at 1a0f173), its TX-lock guard exception narrowed in fb6ddc70 and c56b0f85, a byte that does not leave SPI1 never latched (4df1ab8d), 48 during a fault and logging on change (735250de, 6e087dbf and 311fc288), the guard by GPIO names (e66f9e4d), 58 during an unconfirmed trial tested (514221db, 86336b5); all in openg7250's review | `measure rfpath --step filter`, `--step settle` (c7e48e4); preflight gates keyed protocols on 3b (`preflight --rf-path`); all on ctl/main 5fdd8ad | T-A1-109: c8c67d7 (model and catalogue, tb/v1.1) |
| 0127 `RF_PATH_TEST`, 5-byte form; SEND probe | fd1cd4ef, host and board half, log line per f9a9650a (in openg7250's review) | b0062e2 (`measure rfpath --step atu|send`, the 0.7-4 and 0.7-5 rows), d848157 (preflight's power-off rule), 02cd478 (the reference row); on ctl/main 5fdd8ad | T-A1-111: d179812 (model and catalogue, tb/v1.1; in openg7250's review); T-A1-109's fault case (6e087dbf) next |
| 0128 50 MHz under the flag's cap (protocol 5) | 648b2a1d (a stored C-3 0 keeps 50 MHz closed, as 64e2cd65; on fw/v2); the `LIMIT_FWD_POWER` answer at 50 MHz under the flag (0e4cb997): f906676f; in openg7250's review | 69b45e9 (`measure pwr --key --measurement --section 5`, `--rf-path` file required; RUNBOOK step 10); on ctl/main 5fdd8ad | — (no test: the measurement build is not a release) |
| The flag's cap kept over a `SET_CONFIG` with a C-3 item (fw's bug, measurement build only) | aa4d291e; in openg7250's review | — | — |
| The flag cleared at session end and fault entry, and kept cleared (Annex P "Measurement build"; fw-m2's review) | 5f6f80f2; a `SET_MEASUREMENT_FLAG` in the same pass as a session end applied, not cleared: caa25f5 (fw/v2-m1) | — | — |
| A trial that cannot confirm, on the emulator (A1.8) | — | — | c0a0cb6 (tb/v1.1: `ch394.silent` before `trial.sim`, `gpio.force` for the class 2 case) |
| RUNBOOK: step 1a, the HackRF rule, the gates before step 4 | — | 19192bb; on ctl/main 5fdd8ad, with step 3c (4.2) | — |
| 0122 P-ATU-1 among the build's board values | fbd6b76 (pushed) | — | c8edc24 (model) |
| fw/v2-m1 32de2ea (counted emulator run, 2026-12-07) | holds 0122–0128 with the ids of this table, all host-tested in the whole-workspace run, none measured on a radio (fw). Also in it: 41b2ab9 (a measurement build reads byte 23 non-zero whatever FW_BETA), 611ae7c with f2a916b (fw-m2: `build.sh --measurement-image` emits both slots, the 0.7 file tied to the build's constants), 15f223e (B3.1-b and B3.4-c, level 2) is not in it | — | 27dee168 (the run's bench) |

## 4. Differences between the RUNBOOK and the spec's side

### 4.1 Order

- **Settled (2026-12-06, the openg7250 session):** 0.1 put the unkeyed RF-path checks first
  (step 0), and the RUNBOOK runs them as 3b, after P-RX-2 and the supply constant. Both satisfy
  0123, because no keyed step comes before 3b. The RUNBOOK's order is the better one: the filter
  check reads the generator through "the receive path or a power meter", and the receive path
  needs P-RX-2 first. 0.1 now follows the RUNBOOK and names the step 3b.
- The RUNBOOK adds 0a, 2a, 3a and 11–12, which have no step in 0.1. This is no conflict.

### 4.2 Gates before the first key

**Settled (ctl/main 5fdd8ad):** RUNBOOK step 3c names the three gates below before step 4, and
the rebuild of step 3c before them, as proposed here. Kept for the record:

ctl's keyed-step stop rules match 0.2: dummy loads, wattmeter, operator, provisional limits,
supply, 30 s, PA temperature, and the drive cap of 25 after a reset. They did not name these
gates (0093; `analysis/m4-test-needs.md` section 1):
- P-SYS-1 shown, or a mitigation decided (0093);
- ON8ST's go for keying (E-GO: fw's assert in `BoardRf::key`); on the reserved bench of section 2
  the bench condition gives it while the set-up holds (ON8ST, 2026-12-26);
- the HIS pin facts fw's key sequence needs (E-PINS): SEND, the chain B TX bits, the transmit
  enable, PA10.

Proposal (done): a line in the RUNBOOK before step 4 that names all three, and step 3c before them: the
rebuild with E-PINS and P-TX-1 and its flash (fw-m2's end-to-end check, 2026-12-06; protocols
0.1).

### 4.3 Spec points for ON8ST

Answers of 2026-12-06 (ON8ST, relayed by the openg7250 session): point 4 yes, as step 1a; point 2,
a proposed decision, 0127; point 3, a HIS 90 row asked of the RE side; point 1, within 0127. 0127 accepted
(a) for both questions, and the HackRF attenuator rated as the dummy load (ON8ST, 2026-12-06).

1. **SEND during 0.7.** Identifying SEND unkeyed needs a high-impedance meter on the rear SEND
   contact during a T/R-state-1 test state. 0125 and 0.7 say nothing may be connected to SEND,
   TUNER and ALC. Either that rule allows a passive probe, or SEND is identified with a key.
2. **The ATU latches (P-ATU-1, P-ANT-1).** 0122 has them confirmed by "unkeyed relay clicks per
   bit, then a tune cycle under the measurement build". No command writes the latches unkeyed:
   `RF_PATH_TEST` covers chain A and the T/R lines only, and the freeze rule keeps the latches
   unwritten. A measurement-build route is needed, for example `RF_PATH_TEST` extended to the
   PD13, PG2 and PG5 latches. This could be a proposed decision if ON8ST wants one.
3. **Chain B (P-RF-4, P-RF-5, the RX half of P-RF-1).** No radio check is named. A read-only
   capture of SPI1 (PG11, PD7, PH12) on the factory firmware while it changes band, preamplifier
   and attenuator would give the frames. That is a capture of the factory firmware's behaviour,
   so it is a question for the HIS (a new HIS 90 row), not a product-side measurement.
4. **The capture including transmit (P-TX-1, the transmit enable).** It keys the factory
   firmware before 3b. It needs its own place in the order and ON8ST's go. Without it the
   measurement build cannot key at all, because E-PINS stays open.
5. **One T/R line at a time** (added 2026-12-25). `RF_PATH_TEST`'s T/R state sets PF4, PF6, PC7
   and PH11 together (0125), so step 3b cannot tell which line moves SEND or what PF4 does. If
   step 1a's capture shows two or more lines changing at the same instant, settling (a) and (b)
   of the SEND row in section 3 needs a test state per line, which is not in 0125 or 0127: a
   proposed decision for ON8ST, drafted only if step 1a leaves the question open.

### 4.4 Small points

- Fixed (ctl/main 5fdd8ad): `preflight` holds the keyed protocols, 2.3–2.5 included, until 3b
  has passed (`preflight --rf-path`).
- Fixed (ctl/main 5fdd8ad): steps 4, 5, 9 and 10 have logging commands: `measure pwr5-file` (4);
  `sensors-log`, `sen3-file` and `rf3-file` (5); `sensors-log` and `sen2-file` (9); `pwr2-file`
  (10). Steps 9 and 10 produce board values, so their results go into a spec change, not
  `calibration add` (0094 (b)).
- **The CH394 CHIPV (F2-Q2)** has no command and no spec home: `info` shows the MAC and Table
  M-2's tags, and no tag, log line or register of the spec carries the chip version. It is a
  hardware fact for the HIS, so it is read outside the network interface: in B7, from the product
  image's first run after F1, which prints it on its debug port (openg7250's decision,
  2026-12-08; the F1 test image stays minimal, HIS 90 step 4), and passed to the RE side for the
  HIS through the gate. If ON8ST wants it shown by this firmware on every unit, that is a start
  log line in A1.7 by a proposed decision, and only then a ctl command.
- **The "Unlocks" column names radio runs only** (corrected 2026-12-06 on tb's check). Tests
  whose Annex X3 text runs them on the reference model or the emulator with a simulated value are
  not unlocked by a radio day, and are left out. That is T-A1-102, -105 to -109, -58, -61, -64,
  T-A3-64, -71, -67, -10, -49, -55, T-B10-48, -41, T-B9-07, and T-B8-22 to -24. They run any day. T-A1-87 stays an emulator test too; drill F3 sets P-SYS-10 (0076).
- **Unkeyed relays not in the receive frequency's state (RX filters on the last TX band)**: a known deviation from A3.1b, open until P-RF-1's filter plan (HIS-07). Until P-RF-1 is built in, the image never moves the RF-path relays unkeyed, so after an unkey they keep the last TX band's state, not the one for the receive frequency, and reception on another band goes through the last TX band's filters. Not a keying fault: no relay moves under RF, and the next key's band change settles as any relay move (A3.9a). When P-RF-1 lands, the unkeyed wiring comes for all builds with its own gate review and a rerun of the keying evidence (the gate, 2026-12-27).
- No test checks P-PWR-1's drive mapping on the radio: T-A3-64 and T-B10-48 use a simulated
  P-PWR-1, and T-A3-71 runs on the emulator. If ON8ST wants a radio check of the mapping, it is
  a new test (tb's point).
- `analysis/his-questions-transmit-2026-11-30.md`, question 4, names "protocol 5" for the drive
  mapping per band. That is protocol 6.2 (P-PWR-1); protocol 5 is P-PWR-2.

### 4.5 How the measurement build is flashed (fw-m2's end-to-end check; (a1), agreed by fw)

`build.sh --measurement-image` writes an image for slot A only, and the boot stage starts the
boot record's active slot (A1.8 "Boot stage"). If an earlier install left slot B active, a
measurement image flashed by SWD into slot A does not run.

**Not through install.** A measurement build installed through `UPDATE_*` would be a trial boot,
and Annex P says a measurement build is never confirmed as a trial (A1.8). An unconfirmed trial:
- gets `MAINTENANCE` for every arm (T-A1-24);
- gets 58 for `RF_PATH_TEST` (Table A1-2; 0125);
- rolls back after 60 s or at the next start (T-A1-68), and the protocols remove power between
  steps (0127).

So it could run none of the protocols. That is the spec basis for fw-m2's rule.

**The route, (a1)** (fw, 2026-12-06: the boot record holds no digest or version of the image, so
a valid image written over the running slot starts as that slot's image and the record stays as
it is):
1. Before the flash, with this firmware running: read the running slot (`IDENTIFY` tag 23), and
   check that no trial is pending and no staging is open: `IDENTIFY` tag 10, the update state, is
   not 1 (trial boot) and not 3 (installer, I-3), and `UPDATE_STATUS` shows no transfer in
   progress; ctl's `preflight --flash-before` refuses 1 and 3. Tag 10 = 0 (normal) and
   tag 10 = 2 (rolled back) are both accepted: after a rollback the record already names the
   running slot. With a trial pending, the next start could pick the other slot. (Tag 9 is the
   images' integrity, not the trial state.)
2. SWD-write only that slot's range (slot A or slot B of fw's layout), never the store or the
   boot stage. Read it back and verify it against the image's `SHA256SUMS`.
3. After the reset: `IDENTIFY` tag 23 names the same slot, and the start log, read through
   `READ_LOG`, holds fw's lines "measurement build: P-RF-2 <hex|none> P-RF-3 <hex|none>" and
   "measurement build: chain A bits ..." (fw/v2-m1 0bb3282). They are the proof that a measurement
   build with 0.7's values runs; no version string marks a measurement build (`IDENTIFY` and
   discovery carry numeric versions). For the keying
   build of step 3c, the same route, with its start lines showing the 3b values.
4. Back to the release: the same SWD write with that slot's release image of the same release.
   The other slot keeps the release all along, but it starts only if the running slot's image is
   refused (A1.8 "Boot-stage refusals"), not by itself.

Right after the first install (A1.8a item 9), with no boot record, the boot stage picks slot A.

`build.sh` then emits both slot images of the measurement build (slot B as for the release: the
same build sealed for slot B), both checked and in `SHA256SUMS`: a small change, owner chosen by
openg7250 (`build.sh` last changed in fw-m2's cb495f6).

Not chosen:
- (a2) an SWD write of the boot record to make slot A active. The record is an entry in the
  log-structured store (sequence number and CRC, moved by compaction), not a fixed flash word, and
  the calibration set lives in the same store: a hand-written entry could lose the record or the
  store (fw).
- (a3) a measurement `.g7pk` through install. Ruled out above.

Neither changes the spec.
