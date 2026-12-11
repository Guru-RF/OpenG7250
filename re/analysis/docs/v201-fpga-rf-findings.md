# Xiegu G7250 V2.0.1 against V1.0.1: the FPGA bitstream and the HIS 80 and HIS 85 facts

Static analysis only, 2026-12-11 (openg7250-emu; gate review 50 F1 to F4 applied). Nothing was flashed or run on a radio.
The inputs and decryption are those of `v201-bootloader-findings.md` (Main application images V1.0.1 and V2.0.1,
load address 0x08020000; full sums in `firmware/2026-12-10_Xiegu_G7250_V2.0.1/SHA256SUMS`). FACT = seen in the code;
HYPOTHESIS = inferred. Addresses are in the decrypted images (V1 = V1.0.1, V2 = V2.0.1, Main application).

## 1. FPGA bitstream

- Neither version holds a bitstream or code that programs or verifies an FPGA configuration flash. FACT:
  - V1's strings "[FLASH] Verify:", "[ERR] FPGA Flash verification failed", "[FLASH] Progress:" and "[ERR] FPGA not
    found" (0x0805B600–0x0805B668) are not used by any code. They sit beside the live FPGA bus-check strings, so they
    are probably left over from a removed function (HYPOTHESIS). V2 has none of them.
  - "Wrong flash_id %d" (V1 0x0807D830, used at 0x0803CA3A) is the calibration-record check (record byte 0 must be
    0x0A). It has nothing to do with the FPGA.
  - Neither version uses OCTOSPI; the SPI set is SPI1, SPI2, SPI3 and SPI6 in both. SPI1 drives the RF chains and
    SPI2 the PA bias DAC (HIS 85), SPI6 the CH394 (HIS 40); the device on SPI3 is not identified, so SPI3 is not shown
    not to reach a configuration flash. No path relays flash opcodes over the FPGA bus.
  - Neither image has an FPGA vendor sync word (Lattice, Xilinx, Gowin, Altera, Efinix, Anlogic) or a high-entropy
    block; no 4 KiB block has entropy above 7.47 (the highest are math tables), and the longest 0xFF run is 14 bytes.
    The control-unit images were scanned the same way, with the same result. The method's reach: a bitstream in a
    format not listed above, or split into pieces below 4 KiB, would not be found.
- So nothing in either image configures the FPGA (within the reach above). That the FPGA configures itself from its
  own memory stays HIS 15's HIGH inference ("FPGA"); V2 adds nothing against it. A new V2 output PC2, pulsed before the FPGA init (section 3), may be an FPGA reset or
  reconfiguration line (HYPOTHESIS).

## 2. HIS 80 (FPGA bus) in V2

Unchanged, matched in the code:
- the pins PE0–PE10; PE10 interrupt on the rising edge with a pull-up (V1 0x080217AC, V2 0x080218F4);
- the command latch (V1 0x08039F70 = V2 0x08039D50, the same instructions), the strobe and bus-direction helpers;
- the 0x01 frame: 24 bytes; the NCO words at byte offsets 1, 5 and 19; byte 9 a per-rate calibration byte; byte 23 as
  before;
- the 0x04 reads: 8, 4, 2, 1 samples per DRDY at rate index 0 to 3 (V2 jump table 0x0803910A);
- the 0x02 and 0x03 call sites (only V2's transmit-buffer bookkeeping around 0x03 changed; its bus writes did not).

Changed in V2 (FACT unless marked):
- **A new command 0x0B** (0x08039E5C, called from 0x0803A006): reads 8 bytes; accepted when byte 0 is 0x5A, byte 1
  is 0xA5 and the 8-bit sum of the 8 bytes is 0xFF; the result is kept, and when byte 2 is 1 the init calls a further
  routine (0x08050E00 with 900). What the bytes mean is not known. The pack changes no FPGA image, so whether a radio
  that ran V1.0.1 answers 0x0B is not known (HYPOTHESIS: it always could).
- **The FPGA init sequence**: V1 (0x0803A3A0) sends 0x06, 0x0A, 256 loopback writes on 0x00, then 0x08. V2
  (0x08039F38) first sends 0x08 every 50 ms for up to 2 s until the version reads 1.0.0, then 0x0B, 0x06, 0x0A, the
  256 loopback writes and 0x08.
- **A resync routine** (0x0803A154): sends the 0x01 frame, then 0x05 and 0x06 back to back, and sets a skip counter
  (40); while it is above zero the DRDY handler skips its bus reads. It runs at start (0x080229E4) and from a timed
  path in the main loop (0x08022BC2), with the DRDY interrupt (EXTI15_10) disabled around it.
- **The DRDY interrupt** is enabled in V1's GPIO init (0x08021826); in V2 only after the first resync (0x080229EA).
- **Bus pin speed**: PE0–PE9 from medium (V1 0x0803A3C8, 0x0803A3F0) to very high (V2 0x08039F6A, 0x08039F88).

For HIS 80's rule that new firmware must not send 0x05, 0x06, 0x09, 0x0A: the factory firmware sends 0x06 and 0x0A in
its init in both versions, and V2 sends 0x05 too, in the resync. What they do is still not known (the rule stands as
a rule for new firmware; this is only what the factory firmware does).

## 3. HIS 85 (RF control) in V2

Unchanged, matched in the code: the pins and their RX and TX levels; the initial levels in the GPIO init (PA10, PA11,
PA12, PH10, PH12, PD13, PG2, PG5 high; PC7, PF4, PF6 low); chain B's output enable PH10 and latch PH12; DAC1 at full
scale at start; PA12 low after the SPI1 init; the SPI2 DAC word format (identical address tables); no new SPI or I2C
device. PH13 is driven in both but is not in HIS 85.

Changed in V2 (FACT unless marked):
- **The T/R order.**
  - To TX, V1 (0x0803E338): bias channels 2, 8, 7 from calibration, PF4 low, PC7 high, the chain routines, PF6 high,
    chain A bit 7, PH11 high. V2 (0x0803BF4C): PF4 low, the chain routines, bit 7, PH11 high, then the bias from
    calibration, then PC7 high and PF6 high, with waits between.
  - To RX, V1 (0x0803D03C): bit 7 clear, bias 0, PF6 low, PF4 high, PC7 low, PH11 low. V2 (0x0803BDF0): PF6 low,
    bias 0, PC7 low, bit 7 clear, PH11 low, waits, and only then PF4 high.
- **Power-off and PB14.** Both versions drive PF6, PF4 and PC7 low, leave PH11, write DAC channels 2, 3, 8, 7, 5, 6 = 0
  and set PA12, PA10 and PH10 high. V1 then writes GPIOB's ODR with `ODR &= 0x400` (0x08021F7C), which drives PB14
  (the DAC RESET) and PB12 low as a side effect; V2 writes `ODR &= ~0x400` (0x0802202E), so PB14 stays high at V2's
  power-off.
- **The DAC RESET order at start** is the same in both and is not HIS 85's order: the GPIO init drives PB14 low; the
  DAC init pulses RESET low and releases it (V2 0x08049F60, called at 0x080227F8); only then are bias channels 2, 8, 7
  written 0. V2 pulses the DAC's load line only when the SPI transfer succeeded.
- **The PA bias (Idd) calibration at start** existed in V1 inline in the init (0x08022862–0x08022D94); V2 moves it
  into its own routine (0x0803B6C4, called at every start from 0x08022938) and narrows the stored-value windows. It
  writes channels 2, 8, 7 to 0, then raises one channel at a time by 16 codes every 2 ms, reading Idd from the ADC at
  each step against an over-current limit and servicing the watchdog; it stops (channel back to 0) if TX is
  requested. It drives only the SPI2 DAC channels 2, 8, 7; no T/R line or chain A inside it. PF4 is at its transmit
  level (low) from the GPIO init until after the calibration, in V1 as in V2.
- **New pin PC2**: analog in V1 (GPIOC mode mask 0xC14F at 0x08021690); in V2 (mask 0xC14B at 0x080217B4) an output,
  driven high (0x08022596), then low about 750 ms later and about 100 ms before the FPGA init (0x080225E8). Role not
  known (HYPOTHESIS: an FPGA reset or reconfiguration line).
- **PA8 and PC8**: V1 only sets them high once (0x08021830); V2 runs a state machine (0x08040F4C) that reads PC8 and
  PA8 and drives PC8 (open-drain). Role not known; neither pin is in HIS 85.

## Not settled statically

Where the FPGA takes its configuration from; what PC2, the 0x0B reply, 0x05 and 0x06 do; PA8 and PC8; PH13; the bias
current during the calibration and what PF4 low means while it runs; V2's chain A latch routine was not located (V1's
is at 0x0804958A).

Evidence (git-ignored): `re/emu/.private/v201-analysis/` (disassembly and helper scripts).
