# HIS 90 — Open points that need the real radio

Questions from the product side that the sources and the emulator cannot
settle. Each needs a measurement or a test on the radio. Until then the
statements in the other sections stay as tagged there.

| Question | What is known now | What is needed |
| --- | --- | --- |
| HIS-02: the three NCO words in the FPGA 0x01 frame | The words are big-endian at byte offsets 1, 5 and 19 of the 24-byte frame (HIGH). Offsets 1 and 5 each set a receive-path tuning frequency (MEDIUM); offset 19 is most likely the transmit tuning word (HYPOTHESIS) (`80-rf-fpga.md`). | A capture on the radio including transmit, to confirm offset 19 and map offsets 1 and 5 to the physical receive paths. |
| HIS-07, HIS-11, HIS-12: timing and calibration values | Not in this spec on purpose: stock timing and stock calibration are not hardware facts. | Measurement on the radio. |
| HIS-17: power-up without the Control | Two hypotheses H1/H2 (`20-power.md`, Open). | Observation T0-P2: Main with the CTRL cable disconnected, DC on; does the Ethernet link come up? |
| HIS-19: does the vendor bootloader start an image it did not write; is there a bootloader entry without the Control | Unknown; the bootloaders are not analysed (`15-stock-recovery.md`). | The F1 drill, after the steps below. |
| IWDG start mode | Unknown: set by the IWDG1_SW option byte (`10-reset-clock.md`). | Read in step 2 below. |
| F1-Q1: Main part and package | STM32H725xG or H735xG (MEDIUM); package unknown (`10-reset-clock.md`). | DBGMCU_IDCODE in step 2; the part marking from a board photo. |
| F1-Q3, F1-Q4: supply wiring, state at application start | Supply configuration (MEDIUM, `10-reset-clock.md`); what the vendor bootloader leaves (clocks, VTOR, PRIMASK, caches, peripherals, IWDG, supply configuration) is unknown. | SMPS and LDO pins (VLXSMPS, VFBSMPS, VCAP) and any external use of the SMPS output, from board photos. After F1: the test image records PWR_CR3, RCC_CR/CFGR, VTOR, PRIMASK, CCR (caches), NVIC_ISER and the IWDG state at its first instruction and reports them on USART1. |
| HSE (decision D1) | Not recorded (`10-reset-clock.md`). | The crystal or oscillator marking near OSC_IN/OSC_OUT, from a board photo. |
| F1-Q5: ATU strobe pull resistors | Inactive level high (MEDIUM); board pulls unknown (`85-rf-control.md`). | Continuity or resistance check on PD13, PG2, PG5 to VDD/GND with power off, from board photos first. |
| AXI SRAM over a reset without power loss | The hardware keeps SRAM content through a system reset (MEDIUM, citation not checked; `10-reset-clock.md`); whether the stage that runs before 0x08020000 writes AXI SRAM at 0x2401FF80–0x2401FFFF is not known (`10-reset-clock.md`). | After F1, under the step rule below, with the IWDG as the option bytes leave it: the product firmware writes a pattern there as whole 64-bit words (ECC), resets by software and by watchdog, and reads it back. |
| F1-Q6: AXI SRAM size | 320 KiB (HIGH, `10-reset-clock.md`). | Option bytes (TCM/AXI sharing) in step 2. |
| F4-Q1, F4-Q4, F4-Q5: FPGA bus timing and behaviour | Strobes active high, read data while STB high, big-endian 24-bit values, DRDY most likely rising (all MEDIUM, `80-rf-fpga.md`); set-up, strobe width, release of D0–D7, I/Q order, late-read behaviour unknown. | Logic-analyser capture of PE0–PE10 on the radio running the factory firmware (read only), including a known receive signal to tell I from Q, under the signal-generator rule below. |
| F4-Q6: late DRDY service: FPGA buffering and an overrun flag | Not known; new firmware assumes nothing about what a late read returns: the next block is not contiguous (a gap of unknown length), it may be torn, no flag (`80-rf-fpga.md`). | After F1, under the step rule below, with the product's own test image (not the factory firmware) and a known receive signal under the signal-generator rule below: at each rate index, serve DRDY late on purpose by 1, 2 and 5 DRDY periods, then read 0x04; read the 0x02 flags after a normal, a late and the next normal service (sticky or cleared on read). The signal's phase continuity tells whether the samples read are the newest block, an older block held by the FPGA, or a mix; a 0x02 flag bit that changes only after late services is the overrun flag. |
| F4-Q2, F4-Q3: 0x01 frame fields, DDC0's NCO word | Layout known (`80-rf-fpga.md`); byte 0 and bytes 9–18 meanings and safe values, spectral-inversion flag, DDC0's word unknown. | The same capture with settings changes (frequency, rate) and a known signal on the antenna input, under the signal-generator rule below; FPGA documentation if it can be had. |
| SPI1 chain B: bit meanings and output enable | 24 bit, 3 bytes MSB first, latch PH12, OE PH10 (HIGH); RX band-pass and preselector segments, preamp selector and attenuator, exact bit meanings MEDIUM to HYPOTHESIS; OE polarity taken only from the power-off path; preamp and attenuator at their off value in transmit (PROBABLE) (`85-rf-control.md`). | Radio check in RX, under the signal-generator rule below: a known signal at a fixed level on the selected antenna port, chain A's bit 7 clear in every frame. Latch chain B frames with one bit set at a time, then all clear, and record the received level of the signal for each, on one frequency per band: a band-pass or preselector bit shows as a band-dependent level, the preamp as a gain step, the attenuator as a loss step. With a known frame latched, raise PH10 and record the level again: all chain B outputs drop together if PH10 is the output enable, active low. The transmit (off) value is checked with the keying checks of `85-rf-control.md`, into a dummy load. |
| SPI1 chain A: latch edge, idle level, bit order | One byte, MSB first, SPI mode 0 (HIGH); the outputs take the byte on a rising edge of PA11 (MEDIUM; 74HC595 kind HYPOTHESIS, part not identified); PA11 idle high (MEDIUM); PA10 the active-low output enable (HIGH, from the power-off path only); whether chain A's register also shifts the bits of chain B and ATU transfers on the shared SCK and MOSI is not known (`85-rf-control.md`). | The part marking of chain A's register from a board photo; its datasheet settles the edge. Radio checks in RX, a dummy load on both antenna ports, no RF, no PTT, bit 7 clear in every byte shifted. First, every time: with PA10 high, shift 0x00 into chain A and give PA11 a falling then a rising edge; only then drive PA10 low. Edge and bit order: shift a byte with one of bits 0–6 set, give PA11 a falling edge alone, then a rising edge, and note at which edge that filter relay switches (relay click, or its coil voltage on a probe); repeat for each of bits 0–6 to map each bit to its relay, which confirms the bit order. Shared lines: latch a known chain A frame, shift a chain B frame whose every byte has bit 7 clear and one of bits 0–6 set, give PA11 a rising edge alone, and watch for a relay change (a change means chain A sees the other transfers). |
| ATU latches PD13, PG2, PG5: latch edge, fields, bank order | One byte each on SPI1's shared SCK and MOSI, MSB first, mode 0 (HIGH); the strobe is the latch, its rising edge latches (MEDIUM), inactive high (MEDIUM); no output enable known; PD13 bits 0–1 network style, 2–3 in line or bypass, 4–5 antenna select (MEDIUM); PG2 L bank, PG5 C bank, PG5's elements wired in the reverse bit order of PG2's (MEDIUM), binary weights HYPOTHESIS; the effect of PD13 bits 0–1 both set or bits 2–3 unequal is not known; no write while RF drive is applied, no drive until the relays settle (PROBABLE), settle time unknown; whether a latch shifts other SPI1 transfers is not known; no safe value, power-on state unknown (`85-rf-control.md`). | The part markings from a board photo; their datasheets settle the edge. Radio checks in RX, a dummy load on both antenna ports, no RF, no PTT, chain A's bit 7 clear: first shift 0x00 to each latch with its own rising edge, and record which relays changed at that first write (the power-on state). Then, per latch, shift a byte with one bit set, give the strobe a falling edge alone and then a rising edge, and note at which edge which relay switches (click, or coil voltage on a probe), for every bit. With PD13 set to in line, and only with RX-only firmware on the radio (the analyser has no reverse-power guard), an antenna analyser at low level on the selected port (the other port on a dummy load; no PTT, keys or CAT transmit command, as in the signal-generator rule) shows the L or C step of each PG2 and PG5 bit, which gives the weights and the C bank's order. Shared lines: latch a known byte, shift a chain B frame, give the strobe a rising edge alone, and watch for a relay change. Settle time, per latch: the contact closure against the strobe's rising edge, with no RF; or, into a dummy load at low drive, the forward power when the drive starts at stepped delays after the edge (never a write while drive is applied). These checks are the bench exception to "never pulse them". |
| SPI2 DAC: part, REVERSE strap, PB14 pull-down | Word, clock edge (rising) and load timing from the BU2505FV/BU2506FV datasheet (family HIGH); the product word is the REVERSE-low format with two leading 0 bits (PROBABLE, with the strap); the part is MEDIUM; RESET has an internal pull-up and the DAC no power-on reset, so the bias outputs are unknown until PB14 is driven low (`85-rf-control.md`, "SPI2 word, clock and load"). | The part marking from a board photo. With power off: the REVERSE pin's resistance to GND (a strap to GND reads near 0 Ω, an open or high pin in the kΩ range through the 12.5 to 37.5 kΩ pull-up); PB14's resistance to GND (a board pull-down below about 1 kΩ closes the power-on window). |
| PTT (PH6) level and board pull-up | Active low (PROBABLE); a board pull-up is not known, so the product enables the MCU's internal pull-up unless one is found (`85-rf-control.md`). | The level at PH6 with the PTT contact open and closed; resistance check of PH6 to VDD with power off. |
| F2-Q1: CH394 minimum RST# low time | Closed: at least 1 us, power-on to access 27–35 ms (CH394DS1 table 10-6; `40-ethernet.md`); the maximum SPI clock is closed (62 MHz, CH394DS1). | The package marking: CH394Q, the variant CH394DS1 covers (`40-ethernet.md`). |
| F2-Q2, F2-Q3: CH394 version value, MAC uniqueness | CHIPV at 0x0039; MAC read from the chip, IEEE-assigned at the factory (CH394DS1 §7.1.4; `40-ethernet.md`). | Read CHIPV and the MAC on two units; the package marking (CH394Q, the variant CH394DS1 covers). |
| F2-Q4: INT# board pull-up | Unknown; use the MCU's internal pull-up unless one is found (`40-ethernet.md`). | Resistance check on PC13 with power off; the package marking (CH394Q, the variant CH394DS1 covers). |
| F2-Q5: destination address of received UDP | The receive header has the source only (CH394DS1 §12.2.4; `40-ethernet.md`). | A test: send to unicast, directed and limited broadcast and compare what the chip reports; the package marking (CH394Q, the variant CH394DS1 covers). |
| F2-Q6: SEND duration, and CLOSE during a SEND | SEND gets the peer's MAC by ARP when needed (HIGH); Sn_CTRL reads 0x00 when the command is done; INT_SEND_SUC at completion, INT_TIMEOUT after an ARP time-out (RTIME, default 200 ms; ARP repeated up to RCN = 8 times, HIGH); CLOSE closes directly (CH394DS1; `40-ethernet.md`). What Sn_CTRL 0x00 means, how long a SEND takes, when SEND ARPs again with FARP clear, and what CLOSE does to a SEND under way are not known; new firmware waits for INT_SEND_SUC or INT_TIMEOUT before a CLOSE, and after its own bound resets the chip instead (`40-ethernet.md`). | After F1, under the step rule below, with the product's own test image (not the factory firmware); the LAN only, no RF. A PC on the radio's LAN captures every frame. Per datagram the image records, with the MCU's cycle counter, the time from the SEND write to Sn_CTRL reading 0x00 and to INT_SEND_SUC or INT_TIMEOUT. (a) Durations: UDP SEND to a PC on the link (the first datagram, then the next ones, with FARP clear and set), to an unused address on the subnet (no ARP answer; the capture counts the ARP requests and the time to INT_TIMEOUT), and SEND_MAC to the PC. (b) CLOSE during a SEND: CLOSE at stepped delays after the SEND write (at once, at Sn_CTRL 0x00, then from 10 µs to beyond the INT_TIMEOUT time seen in (a)), to the PC (first datagram and later ones) and to the unused address; the capture shows whether the datagram (and the ARP requests) left, and the image records whether INT_SEND_SUC or INT_TIMEOUT came. The package marking (CH394Q, the variant CH394DS1 covers). |

**Signal-generator rule (F4 rows, the chain B row).** A generator connects to an antenna port
only through an attenuator rated for the radio's full transmit power, or it
must be a reverse-power-protected generator; a dummy load is on the other
antenna port; no PTT, keys or CAT transmit command during the test; probes on
PE0–PE10 are passive (logic-analyser inputs only, nothing driven).

## Safe order of the hardware steps for HIS-19 / F1

For every step: radio in RX, a dummy load on **both** ANT1 and ANT2 (which port
is selected, and the ATU latch state after reset, are unknown; `85-rf-control.md`).
Nothing below writes or erases unless the step says so.

1. **Locate SWD on the Main board.** The Main's SWD pins are PA13 (SWDIO) and
   PA14 (SWCLK) (ST datasheet). The factory application does not reconfigure
   them (HIGH: absent from the pin map), so SWD stays available while it runs.
   Whether pads or a header are reachable on the board is **not known**; look
   for them on board photos first (no wiring with power on).
2. **Read the Main's option bytes via SWD, read only.** ST-LINK in "hot plug"
   mode (no reset, no halt; halting the Main can freeze the PA state). Read RDP,
   BOOT_ADD0/1, WRP/PCROP, BOR, CPUFREQ_BOOST, the IWDG settings (IWDG1_SW and
   the freeze-in-debug bits), DBGMCU_IDCODE (Main expected DEV_ID 0x483) and the
   flash-size register. Never write, never press "Apply": changing RDP from
   level 1 to 0 erases the flash, level 2 is permanent. If the connection fails
   because of RDP level 2, record that and do not retry under reset.
3. **Only if the Main's RDP is level 0: back up the Main's full flash,**
   including the bootloader sector. Back up the Control only after its own
   steps 1–2: its SWD access point is unknown, and its option bytes must be read
   first (expected DEV_ID 0x450); otherwise limit the backup to the Main. The
   dumps are RE-side material: keep them locally, outside any repository, never
   give them to the product side, and analyse them (for the bootloader entry)
   only on the RE side under the clean-room rules. If RDP is level 1, stop here
   and decide with ON8ST: no backup is possible, so a failed F1 could only be
   recovered through the vendor path.
4. **Only then try F1** with a minimal test image, by SWD, which is allowed only
   at RDP level 0 (step 3).
   - **The test image** holds the safe state of `85-rf-control.md`, drives PH9
     high from reset (under H1 the unit otherwise drops power, `20-power.md`),
     and toggles no other pin. It reports that it runs through the Main debug
     console (USART1 TX on PB6, RX on PB7, AF7; VERIFIED) or through a RAM counter read
     over SWD.
   - **Programming:** no full-chip or mass erase. Sector-erase only the sectors
     the image needs (1…n) and write from 0x08020000. Read sector 0 back before
     and after, and compare it with the step-3 backup.
   - **Test:** check whether the vendor bootloader starts the test image. Then
     restore the factory firmware through the vendor update path
     (`15-stock-recovery.md`) and confirm stock works.
   - **Fallback:** if the vendor path fails, restore the application sectors
     1–7 from the step-3 backup by SWD.
