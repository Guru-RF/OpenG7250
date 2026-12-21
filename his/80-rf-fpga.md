# HIS 80 — RF front-end / FPGA interface

**Evidence:** signals and command codes from g7250-base peripherals doc
(VERIFIED in the firmware analysis, i.e. **rests on disassembly**). Emulator
(re/emu D2): a fused GPIOE+FPGA model of this bus, built from the same
disassembly, is accepted by the factory image; this is consistency, not hardware
evidence, and the real FPGA version is unknown. The 0x01 byte offsets are
observed: they are the bytes the factory image writes over this bus in the
emulator (re/emu HIS-02 probe, with settings changes), which agrees with the
disassembly. The roles of the three words are inferred from the values written;
the FPGA's use of the words is not observed. The NCO clock and the absolute
sample rate are not measured.

The RF I/Q front end is an **FPGA reached over an 8-bit parallel bus on GPIOE**
(no FMC), driven by the MCU in software.

## Signals
| Signal | Pin | Use |
| --- | --- | --- |
| D0–D7 | PE0–PE7 | bidirectional data; the MCU switches the pin direction |
| CMD | PE8 (with PE9) | pulsed together to latch a command byte |
| STB | PE9 | per-byte strobe |
| DRDY | PE10 | rising edge signals sample data ready; PE10 can raise EXTI10 |

## Commands
| Code | Function |
| --- | --- |
| 0x00 | loopback/test register: a written byte reads back |
| 0x01 | 24-byte config frame: byte 0 status flags; three big-endian 32-bit NCO words at byte offsets 1, 5 and 19 (HIGH); bytes 9–17, and byte 18's other bits, other fields incl. per-rate calibration (meanings unknown). Byte 18: bits 7:6 most likely the rate index (0–3); bits 2 and 3 most likely the transmit frequency's Nyquist zone (a TX spectral-inversion flag), both clear in the first zone below 61.44 MHz; bits 0, 1, 4 and 5: meaning not known. Byte 23 is not the rate index; meaning of its bits not known. (Byte 18 and byte 23: PROBABLE, **rests on disassembly** of factory firmware V1.0.1 and V2.0.1.) Byte 0: bit 2 is most likely the FPGA's TX enable and bit 0 its RX enable (PROBABLE, **rests on disassembly** of factory firmware V1.0.1 and V2.0.1); bits 1 and 3–7: meaning not known. New firmware **MUST** keep bit 2 clear in every 0x01 write outside a key sequence that passed all A3 conditions; the safe-state rule of `85-rf-control.md` stays; bit 0's effect is a radio check. F4-Q2: the meaning of the other bits of byte 0 and of bytes 9–17, and byte 18's other bits, and safe values for them are **not known**; the values the factory image writes are per-unit data and are not given here |
| 0x02 | status read (flag bits + three 16-bit values incl. ADC peak) |
| 0x03 | TX I/Q write — two signed 24-bit values per sample, each sent most significant byte first (PROBABLE, **rests on disassembly** of factory firmware V1.0.1 and V2.0.1); I/Q order not known. In an even Nyquist zone of the 122.88 MHz scale (transmit frequency above 61.44 MHz) the transmit spectrum is mirrored, and the FPGA most likely does not undo this itself: the two values' order must be swapped there. Below 61.44 MHz no swap. Which value is I is not known (PROBABLE, **rests on disassembly** of factory firmware V1.0.1 and V2.0.1). TX sample pacing against DRDY: not known (F4-Q8, `90-needs-hardware.md`) |
| 0x04 | RX I/Q read — two signed 24-bit values per sample, 8/4/2/1 per DRDY for rate index 0–3 |
| 0x05/0x06, 0x09/0x0A | exist (two pulse commands); role unknown. **MUST NOT** be sent |
| 0x08 | 3-byte FPGA version read |
| 0x0B | exists in factory firmware V2.0.1: an 8-byte read (HIGH, **rests on disassembly**); meaning unknown; whether every FPGA answers it is not known (the V2.0.1 pack changes no FPGA image). **MUST NOT** be sent |

## 0x01 frame and DDC0 (F4-Q2)

- **DDC0 cannot run until byte 0, bytes 9–17, and byte 18's other bits of the 0x01 frame are
  understood.** Tuning DDC0 or setting its rate needs a full frame, and safe
  values for those bytes are not known. The route is a measurement on the radio
  (`90-needs-hardware.md`). Reusing the unit's factory calibration values would
  be another route, but it needs a decision by ON8ST and is not open.
- **Safety:** any 0x01 write while byte 0 is not understood happens only with
  the RF section in the safe state of `85-rf-control.md`: byte 0 may hold a
  transmit enable, which is not excluded.

## Bus cycle (F4-Q1, F4-Q4, F4-Q5)

Evidence for this section: the bus routines of the factory image (firmware
analysis, **rests on disassembly**); no measurement on the radio, no FPGA
documentation. Timing values the factory image happens to produce are not
given here (stock timing).

- **Strobe polarity (F4-Q1):** STB (PE9) and CMD (PE8) are active-high
  pulses: a command byte is latched by raising CMD and STB and then lowering
  both; each data byte by raising STB and then lowering it (MEDIUM: inferred
  from the factory image's pin sequence; the FPGA's sampling edge is not
  documented).
- **Who drives D0–D7 (F4-Q1):** the MCU drives D0–D7 for the command byte and
  for data it writes (0x00, 0x01, 0x03). For a read (0x00 read-back, 0x02,
  0x04, 0x08) the MCU first switches D0–D7 to inputs, then the FPGA drives the
  byte while STB is high; the MCU samples D0–D7 during the high phase of STB
  (MEDIUM, same evidence). When the FPGA releases D0–D7 after a read strobe is
  **not known**: new firmware MUST switch D0–D7 back to outputs only after STB
  is low again, and should not drive them while any read is pending.
- **Set-up time, strobe width, turnaround time (F4-Q1):** **not known**; they
  need a measurement on the radio (`90-needs-hardware.md`).
- **0x04 RX read (F4-Q4):** each 24-bit value is read as three bytes, most
  significant byte first (big-endian), one STB per byte; two values per sample,
  so six strobes per sample (MEDIUM, same evidence). Which of the two values is
  I and which is Q is **not known**. Samples per DRDY: 8/4/2/1 for rate index
  0–3 (MEDIUM, as below).
- **DRDY (F4-Q5):** the active edge is most likely rising (MEDIUM: inferred
  from the interrupt edge the factory image chose, EXTI10 rising only; not
  measured). What the FPGA does when a read comes late: see "Late DRDY
  service (F4-Q6)" below; the meaning of the 0x02 flag bits is not known.
- **Late DRDY service (F4-Q6):** whether the FPGA holds more than one DRDY's
  worth of samples, or reports in the 0x02 status read that a block was not
  read before the next DRDY, is **not known**: the RE gives no buffer depth and
  no meaning for the 0x02 flag bits. A late read may return the newest block,
  an older block the FPGA held, or a torn mix. Until the radio check settles
  it, new firmware MUST NOT assume which samples a late read returns: the block
  read after a late service is not taken as contiguous with the one before (a
  gap of unknown length, handled as a loss), it may be torn, and no flag is
  assumed to report it. Firmware counts its own late services (DRDY edges seen
  against blocks read). Radio check: `90-needs-hardware.md` (F4-Q6).
- **Counting DRDY in hardware (F4-Q7):** PE10's functions in the ST datasheet
  are TIM1_CH2N, DFSDM1_DATIN4, UART7_CTS, OCTOSPIM_P1_IO7, FMC_D7/FMC_AD7 and
  EVENTOUT, with COMP2_INM as an additional function (DS13311 Rev 5, Table 8,
  p74, and Table 9, p104; VERIFIED, datasheet). DS13311 is the STM32H725's
  datasheet; the Main is an H725 or an H735 (`10-reset-clock.md`), and the
  H735's own datasheet is not checked. TIM1_CH2N is the complementary output
  of TIM1's channel 2: TIM1's inputs are CH1 to CH4 only, and the CHxN outputs
  come after the dead-time generator (RM0468 Rev 3, Figure 373, p1556;
  DS13311 §3.31.1, p45). So no timer input channel or external trigger takes
  PE10 as a pin function (VERIFIED). EXTI10 cannot start a DMA transfer:
  DMAMUX1's trigger inputs hold EXTI0 only, and DMAMUX2's the EXTI0 and EXTI2
  muxes (RM0468 Table 119, p674, and Table 122, p675; VERIFIED). The one
  documented path is COMP2. PE10 is COMP2_INM1, selected by INMSEL = 110 in
  COMP_CFGR2 (RM0468 Table 273, p1260; p1271). COMP2's output reaches TIM2's
  external trigger (ETR2) and TI4, and TIM3's TI1, among others (Table 94,
  p555), so TIM2 could count it without the CPU. The other comparator input
  is then always a pin, not an internal reference: COMP2_INP1 (PE9) or
  COMP2_INP2 (PE11) (INPSEL, p1271), or, with WINMODE (COMP_CFGR2 bit 4,
  p1272; §33.3.5, p1261), COMP1's non-inverting input, PB0 or PB2 (COMP_CFGR1
  INPSEL, p1269; Table 273, p1260). All VERIFIED (RM0468). PE9 is the FPGA bus
  STB, which the MCU pulses (above), so it gives no fixed level. **The board
  connections of PE11, PB0 and PB2 are not known.** In analog mode PE10's
  Schmitt trigger is off and its input data bit reads 0 (RM0468 §11.3.13, p516;
  VERIFIED), so with DRDY on COMP2, EXTI10 sees no edge. The firmware would then
  take DRDY from COMP2's interrupt or from the counter. So a hardware count of
  DRDY edges is possible only through COMP2 with a fixed level on PE11, PB0 or
  PB2, and that is **not known**. Until a radio check settles it, new firmware
  counts DRDY edges in software (EXTI10), and edges while interrupts are masked
  (as over a flash erase) are not all counted: the EXTI pending register has one
  bit per line, set at the edge and cleared by writing 1, not a count (RM0468
  §20.6.20, EXTI_CPUPR1, p765; VERIFIED). An edge while EXTI10 is masked in
  EXTI_CPUIMR1 (MR10 = 0: masked, 1: unmasked; RM0468 §20.6.18, p764) sets no
  pending bit, so unmasking the line later gives no interrupt for that edge: the
  pending bit latches only while the line is unmasked (RM0468 §20.5, Table 144
  and the text after it, p751; VERIFIED). This differs from masking in the core
  (PRIMASK), under which the pending bit still latches, once. Radio check:
  `90-needs-hardware.md` (F4-Q7).

## Timing / data
- **NCO:** 32-bit phase words, f × 2³² / f_clk (formula VERIFIED), with
  f_clk = 122.88 MHz as the phase-word scale (MEDIUM: inferred from the scale
  the factory image uses; not measured). The words are given for the first Nyquist zone (0 to f_clk/2).
  For transmit, byte 18 bits 2 and 3 are most likely the transmit frequency's
  Nyquist zone (PROBABLE, see the table). Whether the 0x01 frame carries a
  receive spectral-inversion flag, and where, is **not known** (F4-Q2).
- **Which NCO word is DDC0 (F4-Q3):** offsets 1 and 5 each set a receive-path
  tuning frequency (MEDIUM, see "Open"); which of them drives ADC0/DDC0 is
  **not known** and needs the capture of `90-needs-hardware.md`.
- **Sample rate:** rate index 0–3 → 384/192/96/48 kS/s I/Q; DRDY (PE10) at
  ~48 kHz (MEDIUM; absolute rate unmeasured).

## Open

- Strobe polarity and timing, and bus turnaround (who drives D0–D7 when): not
  measured. Bus contention is a hardware risk.
- 0x01 frame: the meaning of bytes 9–17, and byte 18's other bits, and safe
  values for the per-rate calibration bytes among them are unknown; the meaning
  of the flag bits in byte 0 is unknown apart from bits 2 and 0 (most likely TX
  and RX enable, PROBABLE, see the table); the spectral-inversion flag is
  answered for transmit only (byte 18 bits 2 and 3, PROBABLE, see the table);
  for receive its position is unknown.
- The three NCO words: offsets 1 and 5 each set a receive-path tuning frequency,
  independently of each other (MEDIUM: inferred from the values the factory
  image writes in the emulator; FPGA use not observed); offset
  19 is a third tuning word, most likely the transmit tuning word (PROBABLE,
  **rests on disassembly** of factory firmware V1.0.1 and V2.0.1). The configuration frame carries transmit
  status bits: that they are the FPGA's transmit enable is PROBABLE, and that
  they sit in the status byte (byte 0) is PROBABLE. Which physical receive path each of offsets
  1 and 5 drives, and the transmit role of offset 19, need a capture on the
  radio including transmit (`90-needs-hardware.md`).

## The emulator's FPGA model (0134)

The emulator's FPGA model, for an emulator-only build (0134), is described in
re/emu; it is not the radio and changes no tag above.
