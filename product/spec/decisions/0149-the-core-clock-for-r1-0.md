# 0149 — The core clock for r1.0

- Status: accepted (ON8ST, 2026-12-22, (a1), relayed by the openg7250 session): 64 MHz for r1.0;
  48 and 96 ksps without loss; 192 ksps offered with every loss marked and counted; fw-m4's
  levers (iii) and (iv) as cost work; (b) a later decision once RM0468 and DS13311 are cited;
  fw's no-clock-code rule stands. Proposed 2026-12-22, from fw-m4's worst-path count of the
  sample-ready (DRDY) service on fw/v2-m4 8b798c0d, sent to this session by fw-m4 in three parts
  at the openg7250 session's request; draft by this session the same day.
- Date: 2026-12-22
- Builds on: 0004 (the offered rates; 384 ksps only with an SPI clock of about 50 MHz or more),
  0045 (the safe state from the boot stage at the reset clock), 0075 (the fault path), 0142 (DDC0
  beside a DUC stream), A3.10 and its sample-ready work guard (DL1, spec ba97dbad); B6.7, B11.7,
  T-B6-09; [HIS] HIS 10 (clock, supply, F1-Q2, F1-Q4), HIS 40 (the CH394's SPI clock), HIS 80
  (the FPGA bus, F4-Q1).
- Question for ON8ST: the firmware runs on the 64 MHz HSI with no PLL, and fw's standing order
  is that no clock code is written without ON8ST's word. At 64 MHz the DRDY service alone takes
  more than A3.10's 500 µs per ms at 192 ksps, so DDC0 at 192 ksps loses samples, counted. For
  r1.0, does the firmware (a) stay at 64 MHz with 96 ksps as the highest rate without loss, (b)
  run the core from PLL1 at a named higher clock, or (c) stay at 64 MHz and take code levers
  first?
- The figures below are a count of instructions on the emulator build's listing, not a
  measurement on the radio; on the radio they are a floor (see Context).

Worded 2026-12-22, before ON8ST decides (the gate's review 252, d3b2fab9, N1, through the
openg7250 session): the counter for DL1's shed blocks named as fw raises it, `rx_late` with byte
30 bit [0] (fw 69daadda), and T-B6-09 under (a1) said accordingly; `rx_lost` for the skipped
packets confirmed by fw-m4 the same day.

Applied (2026-12-22, at acceptance of (a1)): A3.10 (the 64 MHz figure and its consequence at
192 ksps), B6.7 (48 and 96 without loss, 192 offered with counted losses), T-B6-09 (48 and 96
without loss; 192 judged by the marks), Annex X1 D36; `ddc_rates` unchanged (0x07).

Corrected 2026-12-22 (fw-m4's recount; see "Correction" in Context): the figures, and 96 ksps
without loss from fw/v2-m1 eec20e76 on; carried into A3.10, B6.7, T-B6-09, the release notes and
the checklist.

## Context

**What the DRDY service costs at 64 MHz** (fw-m4, from the listing of the `emu-keys-ddc0` image
of fw/v2-m4 8b798c0d; the handler's longest path, each callee charged its own longest path;
one instruction a cycle at 64 MHz, the emulator's model as fw's code records it; exception
stacking, about 22 cycles an entry, not counted). DRDY comes at 48 kHz, 52.8 kHz with the 10 %
tolerance fw's code allows ([HIS] HIS 80, MEDIUM, unmeasured); a DRDY carries 8, 4, 2 or 1
samples at 384, 192, 96 or 48 ksps. Corrected count (fw-m4, 2026-12-22; see the note below): a
normal on-time take is 449 instructions plus 86 a sample a DRDY on 8b798c0d, 384 plus 86 with
levers (iii) and (iv) in fw/v2-m1 eec20e76; a late serve 503 plus 86 on 8b798c0d, 468 plus 86
with eec20e76.

| Rate (ksps) | 8b798c0d: instructions a DRDY (late) | µs a ms at 48 kHz | of DL1's 500 µs (at 52.8 kHz) | eec20e76: instructions (late) | µs a ms | of 500 µs (at 52.8 kHz) |
|---|---|---|---|---|---|---|
| 384 | 1137 (1191) | 853 | 171 % (188 %) | 1072 (1156) | 804 | 161 % (177 %) |
| 192 | 793 (847) | 595 | 119 % (131 %) | 728 (812) | 546 | 109 % (120 %) |
| 96 | 621 (675) | 466 | 93 % (102 %) | 556 (640) | 417 | 83 % (92 %) |
| 48 | 535 (589) | 401 | 80 % (88 %) | 470 (554) | 352 | 70 % (78 %) |

Cross-check: emu's keyed runs at 48 ksps put the core in the DRDY handler about 35 % of the time,
against 40 % from the corrected count on 8b798c0d. No SPI6 transfer runs in the service.

**Correction (2026-12-22, after acceptance; fw-m4, relayed and confirmed by the openg7250
session; gate review 257 cleared eec20e76).** The first count took the watch's first-edge path
for the normal serve (254 plus 86 a sample a serve, 390 plus 86 a DRDY); the normal on-time take
also writes the ring and calls the bus read a second time, 313 plus 86 a serve. The table above
is the corrected one; the first table read 734 instructions and 550 µs a ms at 192 ksps, 562 and
422 at 96. (a1)'s conclusion holds (192 and 384 over the budget at 64 MHz, 48 within it), with
one dependency: 96 ksps is within the budget at the DRDY tolerance only from eec20e76 on (92 %);
on 8b798c0d it was 102 % there. The release image carries eec20e76 or later.

Consequence: at 192 ksps DL1 (A3.10) must shed about 8 to 17 % of the DRDYs from eec20e76 on (1 −
500/546 at 48 kHz, 1 − 500/600.6 at 52.8 kHz; on 8b798c0d 16 to 24 %) even with nothing
else running, each an unintended loss (B11.7), so T-B6-09 ("each offered rate streams without
loss") cannot pass at 192. **How such a loss is counted.** fw counts a block DL1 sheds as a late
service of the sample-ready signal: `rx_late` (Table M-6; decision 0130), estimated through the
stream's grid, with byte 30 bit [0] and the sequence skip of B11.7 (fw/v2-m1 69daadda, `rx.rs`
`late_services`; the gate, review 252's N1). Table M-6 also counts in `rx_lost` the packets
skipped in the sequence numbers for samples lost before packing, counted or estimated, and fw
raises it so (fw-m4, 2026-12-22, on 8b798c0d): the next edge served finds the shed blocks and
hands them to the ring as lost (`board/app/src/rx.rs` lines 181–187, `push_lost`); the packer
counts the dropped partial packet and the packets the lost samples would have filled, rounded up
(`crates/radio/src/ddc.rs` lines 514–517, `samples_lost`); `board/app/src/net.rs` line 2566 sets
`rx_lost` in the statistics; `rx_late` is counted beside it from the late services. The packer's
count is host-tested in `ddc.rs`; the board line that hands the shed blocks to the ring (rx.rs
183–187) is neither host-tested nor pinned by fw's build check, which pins the shed path and its
order only (fw-m4's correction, the same day). So a shed block shows as byte 30 bit [0], the
sequence skip, `rx_lost` and `rx_late`; no finding against Table M-6. Two limits fw-m4 names: a
shed block is counted only once a later edge is served, so if DDC0 stops first the stop's rule
applies and the ring's content is discarded with no loss counted (B11.7; spec d8a4468e); and a
reader stop inside the warm-up after a long loss leaves up to 63 blocks of that warm-up
uncounted in `rx_lost` (fw-m2's N1), the long loss itself counted. 48 ksps fits; 96 ksps fits
from eec20e76 on (see the correction above). 384 ksps is not
offered on this board anyway until P-NET-1 shows an SPI clock of about 50 MHz or more (B6.7).

**On the radio these figures are a floor.** GPIOE through AHB4, the DSBs, flash fetches and the
FPGA bus's own set-up, strobe and turnaround times ([HIS] HIS 80 F4-Q1, not known) take more. Of
the 86 instructions a sample, 36 are the emulator build's waits for a bus time of 0 ns; the
radio's waits are not known until F4-Q1 is measured. Until then 192 and possibly 96 ksps depend
on the bus waits as much as on the core clock.

**The clock today** (fw-m4, from 8b798c0d): HSI 64 MHz, no HSE, PLL1 to PLL3 off, every bus
divider /1, voltage scale 1, the SMPS feeding the LDO at 2.5 V ([HIS] HIS 10, MEDIUM); flash
3 wait states and WRHIGHFREQ 2, set by the boot stage for 64 MHz. The HSE frequency is not in the
HIS (F1-Q2, the HIS's decision D1), so no clock can come from it; the clock the vendor bootloader
leaves at entry is not known (F1-Q4; radio day B6a).

## Options

### (a) 64 MHz for r1.0; 96 ksps the highest rate without loss

- No clock change. The release notes and Annex X1 state that DDC0 at 192 ksps loses samples
  (about 8 to 17 % at 64 MHz from eec20e76 on, more on the radio once the bus waits are known), shown as sequence
  skips with byte 30 bit [0], the skipped packets in `rx_lost` and the late services in
  `rx_late` (see Context); 96 and 48 ksps run without loss; 384 ksps stays
  not offered (B6.7).
- A sub-choice for ON8ST: (a1) 192 stays offered in `ddc_rates` (0x07), with the loss stated, and
  T-B6-09 judges 48 and 96 without loss and 192 with every loss marked and counted (each skip
  with byte 30 bit [0], `rx_lost` by the packets skipped, `rx_late` by the late services); or (a2) the offered set is 48 and 96 (`ddc_rates` 0x03), a
  request for 192 refused with reason 3 (B6.7), so no host meets the loss without being told.
  (a1) keeps hosts that only know 192 working, with gaps; (a2) keeps "offered means without
  loss". This draft leans to (a1) with the known limit, as many P2 hosts default to 192.
- Cost: spec B6.7 (one sentence), Annex X1 (one entry), T-B6-09 (192 out of the without-loss
  set, or (a2)'s refusal), release notes; fw none. Radio checks: none beyond today's.

### (b) PLL1 from the HSI to 128 MHz

- The core runs from PLL1 fed by the HSI, so no HSE fact is needed. fw-m4 names 128 MHz: the
  smallest multiple of 64 MHz that brings every rate under DL1's budget with the tolerance, if the
  service stays bound by instructions as on the emulator (384 ksps 808 to about 404 µs a ms, 445
  at 52.8 kHz, 89 %; 192 ksps 550 to about 275, 303). 192 MHz would leave more room (384 ksps
  about 269, 296) but needs SPI6 at /12, which fw cannot cite the SPI prescaler for.
- PLL1 example (fw-m4): DIVM1 8 (an 8 MHz reference), DIVN1 32 (VCO 256 MHz), DIVP1 2. RM0468's
  PLL input and VCO ranges must be cited before these values are used.
- What must be cited first, none of it read on the product side yet (`sources.md`
  [STM32H72x]: DS13311 relayed, RM0468 to get its entry once read): RM0468's flash wait-state and
  programming-delay table for the chosen AXI clock and voltage scale; the PLL ranges; DS13311's
  maximum frequency per voltage scale and the AHB and APB maxima. The latency is set before the
  switch.
- What follows the clock in the firmware (fw-m4, 8b798c0d): one constant, `CORE_HZ` (and
  `fpga_gate::CORE_HZ`), from which the cycle limits derive or against which they are asserted
  (flash's limits, the watchdog-gap and TX-path sampling, `CYCLES_PER_US`, the load line, the
  update's verify bound, the FPGA bus waits); SPI6 to the CH394 from PCLK4/4 = 16 MHz to /8 to
  stay at 16 MHz under HIS 40's board bound of about 17 MHz; TIM6 (the backstop's 1 ms) and TIM7
  (the keyer's 1 µs) prescalers from 63 to 127; embassy's time driver told the clock. Literals
  to redo: the 1 µs `delay(64)` of the chain A latch pulse and of the RF-path test (three
  places), and the PA DAC's LD width (4 cycles for at least 50 ns). Unchanged if their kernel
  clocks stay the HSI: SPI2 (the PA DAC, 4 MHz), the ADC, the console UART.
- What stays: the boot stage keeps 64 MHz, so the safe state's 18.3 µs against A3.6's 20 µs is
  unchanged; the fault path in the application gets faster. Only an entry clock below 64 MHz
  (F1-Q4) threatens either, as today.
- Radio checks it needs: the entry clock (F1-Q4, radio day B6a) before the first install, as
  today; the supply current at the higher clock and voltage scale, which the HIS does not bound
  (HIS 10 gives the SMPS-to-LDO wiring only, MEDIUM; DS13311's current tables are not read); the
  DDC0 rates without loss on the radio with the measured bus waits (F4-Q1). On the emulator:
  emu to say whether its clock model follows the firmware's PLL writes; if it runs one
  instruction a cycle at a fixed rate, the emulator will not show the gain, and T-B6-09 at 192
  has no evidence short of the radio.
- Cost: fw the clock set-up in the application (not the boot stage) and the list above, a new
  decision-sized review by the gate; spec a sentence in B6.7 or the build notes naming the clock
  and its sources, `sources.md` RM0468 and DS13311 read and cited; HIS a supply-current row;
  emu the clock model; the radio day the checks above.

### (c) 64 MHz with code levers first

fw-m4's levers, none taken; the gains in instructions a DRDY at 192 ksps (from 734):

- (i) No wait code for a 0 ns bus wait in the emulator builds: -144 (to 590, 443 µs a ms, 89 %;
  97 % at 52.8 kHz). The emulator then runs a code shape the radio's build does not; no gain on
  the radio; the gate's view needed.
- (ii) DL1's budget raised above 500 µs: 192 ksps needs about 550 to 610 µs a ms (700 with late
  edges), 384 about 810 to 890. Thread mode and the safety executor keep less of each ms; a spec
  change to A3.10 and the gate's view of the safety timing.
- (iii) The serve's bookkeeping (130 a DRDY: the watch's time read and grid, the ring write, the
  counters): gain not known until tried, at most 130 (to 604, 453 µs a ms).
- (iv) The 0x04 command's forbidden-code search, fixed for this command: about -30. The check
  then rests on the type alone; the gate's view needed.
- (i), (iii) and (iv) together, at most: 192 ksps to about 430 to 460 instructions. 384 ksps stays
  over 500 µs a ms at 64 MHz with any of them (its read alone is 713 a DRDY, 535 µs a ms).
- On the radio only (iii) and (iv) gain, and the bus waits add; so (c) can bring 192 under the
  budget on the emulator but not show it holds on the radio.
- Cost: fw per lever, with the gate's view for (i), (ii), (iv); spec A3.10 for (ii).

## Recommendation

For ON8ST. This session's reading: (a1) for r1.0, with (c)'s (iii) and (iv) left to fw and the
gate as ordinary cost work, and (b) as a later decision once its sources are read and its radio
checks are done. Reasons: (b) rests on facts not yet cited on the product side (wait states,
PLL ranges, maxima per voltage scale) and on an unknown supply current, and the emulator may not
show its gain; on the radio, 192 ksps depends on the unmeasured bus waits as much as on the
clock, so even (b) cannot promise 192 without loss before the radio day. (a1) states the limit
honestly with the counters the spec already has (B11.7) and keeps 192 usable. If ON8ST prefers
that "offered" keep meaning "without loss", (a2).

## Consequences

- Accepted (a1), applied as above. fw's standing order (no clock code without ON8ST's word)
  stands; (iii) and (iv) of (c) are fw's cost work; (b) comes back as a new decision once its
  sources are cited.
- With (a): B6.7 and Annex X1 name the limit, T-B6-09 changes, the release notes state it.
- With (b): RM0468 and DS13311 read and cited first; fw's clock set-up and the constants above;
  the radio checks above; a gate review.
- With (c): per lever, as above.

## Sources

- fw-m4's report on the DRDY worst path of fw/v2-m4 8b798c0d (fw's work folder, not on a
  branch), sent in three parts to this session on 2026-12-22 at the openg7250 session's request;
  fw/v2-m4 8b798c0d (checked on the branch).
- [HIS] HIS 10 (the part, the SMPS-to-LDO supply wiring, MEDIUM; F1-Q2 the HSE, F1-Q4 the entry
  clock), HIS 40 (the CH394's SPI clock, about 17 MHz seen, MEDIUM), HIS 80 (DRDY at 48 kHz, the
  bus cycle, F4-Q1), at his/next d59fc16f.
- `sources.md` [STM32H72x] (DS13311 relayed, not read; RM0468 not read).
- Spec A3.6, A3.10, B6.7, B11.7, T-B6-09, Annex X1; `analysis/radio-day-checklist.md` B6a;
  decisions 0004, 0045, 0075, 0142.
