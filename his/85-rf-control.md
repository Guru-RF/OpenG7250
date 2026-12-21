# HIS 85 — Main RF control (T/R, filters, PA bias, metering)

**Why this section exists.** Under decision 0023 the first product is the Main
firmware, and the Main drives the RF section: T/R switching, the filter relays
and the PA bias DAC. Pins left at reset defaults or driven by accident can key
the PA or bias it without drive, with no protection. Even an RX-only build MUST
hold these parts in the safe state below.

**Evidence:** g7250-base `main_unit/docs/peripherals.md` (SPI1, SPI2, ADC1 and
DAC1, GPIO pin map) and `main_unit/docs/flow.md` (power-off), **rest on
disassembly**; the DAC word, clock edge and load timing are from the Rohm
BU2505FV/BU2506FV datasheet (TSZ02201-0RLR0GZ10140-1-2, Rev.001, 11 Dec 2015; see "SPI2").
Tags per line. Nothing here is measured on hardware.

## Safe state at reset

New Main firmware MUST establish this state before anything else in the RF
section, and return to it whenever it is not transmitting.

| Part | Pins | Safe state | Tag |
| --- | --- | --- | --- |
| SPI2 PA DAC | RESET PB14 | **The first RF-section step**, before any other RF-section pin: drive PB14 low (all DAC outputs to VrefL). Keep it low until bias channels 2, 7 and 8 have each been written 0, or release it only once nothing else can write the DAC before that. Then bias channels 2, 7, 8 at 0 whenever not transmitting. Known exposure: from power-on until PB14 is driven, the bias outputs are unknown (the DAC has no power-on reset and RESET has an internal pull-up; a board pull-down on PB14 is not known; see "SPI2") | VERIFIED (PB14 low forces VrefL, datasheet); window HIGH |
| T/R lines | PF4, PF6, PC7, PH11 | RX levels: PF4 high; PF6, PC7, PH11 low | levels VERIFIED; function of each line HYPOTHESIS |
| SPI1 chain A (TX low-pass bank + T/R) | latch PA11, output enable PA10 | output enable inactive (PA10 high) until a frame with bit 7 clear has been latched | HIGH |
| SPI1 chain B (RX band-pass, preamp, attenuator) | latch PH12, output enable PH10 | output enable inactive (PH10 high) until a known frame has been latched | HIGH |
| ATU latches | CS/latch PD13, PG2, PG5 | drive the strobes to the inactive level (high, MEDIUM) and never pulse them; no safe latch value is known | HIGH (pins); MEDIUM (inactive level); safe value unknown |
| DAC1 OUT1 | PA4 | RF-gain control voltage; safe level unknown | VERIFIED (pin) |
| PD12 | PD12 | unknown output (TIM4_CH1 capable); keep low | HIGH (pin); role unknown |
| PA12 | PA12 | unknown output; no safe level known | VERIFIED (output); role unknown |
| PC2 | PC2 | pin in use, role unknown: an output in factory firmware V2.0.1, analog in V1.0.1 (HYPOTHESIS: an FPGA reset or reconfiguration line). New firmware leaves it at its reset state (not driven) until this HIS gives a role | HIGH (pin in use, **rests on disassembly**); role unknown |
| PA8, PC8 | PA8, PC8 | pins in use, role unknown: factory firmware V2.0.1 drives and reads them (PC8 open-drain). New firmware leaves them at their reset state (not driven) until this HIS gives a role | HIGH (pins in use, **rests on disassembly**); role unknown |
| PH13 | PH13 | pin in use, role unknown: driven by the factory firmware. New firmware leaves it at its reset state (not driven) until this HIS gives a role | HIGH (pin in use, **rests on disassembly**); role unknown |
| CH394 | RST# PB5 | held low (in reset) until the product brings it up (`40-ethernet.md`) | VERIFIED |
| Main codec | reset PB10 | held in reset unless used (`50-audio.md`) | VERIFIED |
| USART2 TX | PD5 | idle level, never low (`70-interlink.md`) | VERIFIED (pin) |

The output-enable lines PA10 and PH10 are active low: high disables the
shift-register outputs (HIGH: interpretation of the power-off writes). Factory firmware
V2.0.1 sets the same output-enable levels at power-off (**rests on disassembly**); the tag is
unchanged. The chip type behind them is of the 74HC595 kind (HYPOTHESIS).

## SPI1 — filter and switch shift registers (HIGH)

- SPI1 is transmit-only: SCK PG11, MOSI PD7 (AF5), no MISO; 8-bit frames,
  SPI mode 0.
- **Chain A** (8 bit; latch PA11, OE PA10): bits 0–6 select one TX low-pass
  filter each (7 bands, HF to 6 m; HIGH); **bit 7 is a T/R relay or PA-enable
  line** (HIGH). Bit 7 MUST be clear in every frame while not transmitting.
- **Chain A frame, latch and idle level:**
  - Bit order: the frame is one byte, shifted MSB first in SPI mode 0, the same
    SPI1 set-up as chain B's (HIGH). "Bit n" above is bit n of that byte: bit 7
    is the first bit on MOSI.
  - Latch edge: the outputs take the shifted byte on a **rising edge** of PA11
    (MEDIUM: the line goes high once a frame is complete; this is the storage
    clock of the 74HC595 kind, itself HYPOTHESIS, and the part is not
    identified). On a part of that kind a falling edge changes nothing, and any
    rising edge latches whatever the register holds at that moment.
  - Idle level: PA11 high between frames (MEDIUM: inferred from the level the
    factory image leaves it at; not observed on the hardware, not in a
    datasheet).
  - Shared lines: SCK PG11 and MOSI PD7 also serve chain B and the ATU
    latches. Whether chain A's register also shifts in the bits of those
    transfers is **not known**; if it does, a rising edge of PA11 latches
    whatever byte was shifted last, bit 7 included.
  - For the product: give PA11 a rising edge only directly after a chain A
    frame, once its last bit has left SPI1 (end of transfer), with no other
    SPI1 transfer in between; and keep PA10 high until a frame with bit 7
    clear has been latched, so an edge before then cannot drive a relay or
    bit 7.
  - Radio checks (`90-needs-hardware.md`): the part marking from a board photo
    (its datasheet then settles the edge); the edge and the bit order with
    bits 0–6 only.
- **Chain B** (24 bit, 3 bytes MSB first; latch PH12, OE PH10): RX band-pass
  and preselector segments, preamp selector, attenuator (HIGH; exact bit
  meanings MEDIUM to HYPOTHESIS).
- **ATU latches** (8 bit each, the CS line is the latch): PD13 (network style,
  bypass/enable), PG2 and PG5 (the two reactance banks) (HIGH).
- **ATU strobe polarity (F1-Q5):** the latch strobes (PD13, PG2, PG5) are
  inactive high (MEDIUM: inferred from the level the factory image starts them
  at; the latch part and its active edge are not identified). Whether the board
  has pull resistors on them is **not known**; between reset and the
  firmware's GPIO set-up the MCU pins are high-impedance, so a floating strobe
  cannot be excluded (`90-needs-hardware.md`).
- **ATU latch frames, data bus and fields:**
  - Data bus: the same SCK PG11 and MOSI PD7 as chains A and B, one byte per
    latch, MSB first in SPI mode 0 (HIGH: one SPI1 set-up serves every SPI1
    device). Each strobe is that latch's only select line; no output-enable
    line is known for the ATU latches, so their outputs follow each latched
    byte at once (MEDIUM).
  - Latch edge: the outputs take the shifted byte on a rising edge of the
    strobe (MEDIUM: as chain A's PA11; the part is not identified). Whether a
    latch also shifts in the bits of other SPI1 transfers is **not known**
    (as for chain A): give a strobe a rising edge only directly after that
    latch's own byte, with no other SPI1 transfer in between.
  - PD13 (control): bits 0–1 the network style, bits 2–3 ATU in line (set)
    or bypassed (clear), bits 4–5 the antenna select (all MEDIUM, from the
    factory image's use of the byte; the relay behind each bit is not
    observed). Bits 6–7: no known function. Constraint (HYPOTHESIS): the effect
    of bits 0 and 1 both set, or of bits 2 and 3 unequal, is not known; write
    neither until the relay map is done.
  - PG2 and PG5 (reactance banks): one 8-bit value each, PG2 the L bank and
    PG5 the C bank (MEDIUM). PG5's elements are wired in the reverse bit order
    of PG2's: byte bit n on PG2 matches rank 7−n on PG5 (MEDIUM); each bit
    switching one element of binary weight is HYPOTHESIS.
  - Safety (PROBABLE: these relays sit in the RF path): no write to PD13, PG2
    or PG5 while RF drive is applied, and no RF drive after such a write until
    the relays have settled. The settle time is not known (radio check in
    `90-needs-hardware.md`).
  - No safe latch value is known, and the latch state after power-on is not
    known (see "Safe state at reset" and "Antennas"). The radio checks of
    `90-needs-hardware.md` are the bench exception to "never pulse them".

## Antennas

- Two antenna ports on the rear, ANT1 and ANT2 (SO-239, 50 Ω) (VERIFIED,
  teardown video and manual).
- The antenna selection is most likely bits 4–5 of the PD13 ATU latch
  (MEDIUM). Like the other ATU bits, it has no known safe value; leave the latch
  unwritten until this is confirmed.

## SPI2 — PA bias and drive DAC (VERIFIED)

- Part: 8-channel 10-bit serial DAC of the BU2506FV type (family HIGH, part
  MEDIUM). Bus: SCK PB13, MOSI PB15 (transmit-only, mode 0); load strobe LD
  PB12 (high latches the word); RESET PB14 (active low, forces all outputs to
  VrefL).
- Channel map:

| Ch | Function |
| ---: | --- |
| 1 | drive level |
| 2 | driver-stage bias |
| 3 | fan |
| 4 | unused |
| 5 | unknown (enable or reference, HYPOTHESIS) |
| 6 | power reference |
| 7 | final stage 2 bias |
| 8 | final stage 1 bias |

- Bias channels 2, 7 and 8 MUST be 0 whenever the radio is not transmitting.
  Safe bias values for transmit are not part of this spec (they depend on
  per-unit calibration and must be established by measurement).

### SPI2 word, clock and load

From the public Rohm BU2505FV/BU2506FV datasheet (TSZ02201-0RLR0GZ10140-1-2,
Rev.001, 11 Dec 2015). The datasheet lines hold for the family (HIGH): one
datasheet and one timing table cover the BU2505FV and the BU2506FV, and only
the AO9 and AO10 test outputs differ (named below). The part is MEDIUM (see
above).

- **Word** (datasheet): 14 bits, a 4-bit address D0–D3 followed by 10 data
  bits D4–D13. The address goes first, LSB first (D0 is the first bit on DI).
  D3–D0 is the output number in binary: 0001 selects AO1 up to 1000 for AO8.
  0000 and 1011 to 1111 select no output; 1001 and 1010 are test outputs on
  the BU2506FV and MUST NOT be selected.
- **Data bit order** (datasheet): set by the REVERSE pin, which has an internal
  pull-up (25 kΩ typical). REVERSE high or open: data LSB first (D4 right
  after the address). REVERSE low: data MSB first (D13 right after the
  address). Code 0 gives VrefL; code n gives VrefL + n × (VrefH − VrefL) / 1024.
- **Word for the product** (PROBABLE, with the REVERSE strap): the datasheet's
  REVERSE-low format, padded with two leading 0 bits to two 8-bit SPI frames,
  each MSB first: two 0 bits, the 4-bit address LSB first, then data bits 9
  to 0. For channel c and code v the bytes are (reverse4(c) << 2) | (v >> 8),
  then v & 0xFF; for channel 1 that is 0x20 | (v >> 8). The padding is HIGH:
  only the last 14 bits clocked before LD count, and the first 2 leave on DO.
- **REVERSE strap**: most likely tied low on the board (PROBABLE). The only
  evidence is the bit order the factory image sends (disassembly: data MSB
  first); the pin is not checked on the board.
- **Clock edge** (datasheet): DI is taken on the **rising** edge of CLK. SPI
  mode 0 (CPOL 0, CPHA 0) changes MOSI on the falling edge, so the DAC samples
  a stable bit (mode 0 on the radio: VERIFIED, disassembly). Limits: CLK at
  most 10 MHz; CLK low and CLK high each at least 50 ns; DI setup to the CLK
  rising edge at least 20 ns, hold after it at least 40 ns; CLK rise and fall
  times at most 50 ns.
- **SCK bound:** 10 MHz is the chip's limit only (VERIFIED, datasheet). The
  board link (PB13, PB15, traces) is not measured, so the safe bound is the
  lower value: about 6.1 MHz, the upper value seen in use on that link
  (MEDIUM), until the link is measured.
- **Load (LD) timing** (datasheet): LD is level-triggered. While LD is high
  the shift register goes through to the latch of the addressed output, and
  CLK MUST NOT change while LD is high. Last CLK rising edge to LD rising
  (load setup, tCHL): at least 50 ns. LD high width (tLDH): at least 50 ns.
  LD falling to the next CLK edge (load hold, tLDC): at least 50 ns. The output
  reaches its value within 1/2 LSB 7 µs typical, 20 µs at most after the load
  (tLDD, load up to 100 pF).
- **LD on the radio** (VERIFIED, disassembly): PB12 idles low and gets one high
  pulse after each two-byte transfer. Its width and its gap after the last
  clock are not measured. For the product: raise PB12 only after SPI2 has
  finished the transfer (end of transfer, not transmit-buffer empty), keep it
  high at least 50 ns, and start the next transfer only after it has been low
  again for at least 50 ns.
- **RESET** (datasheet): active low, at least 50 ns (tRTL). It sets every output
  latch low, so every output goes to VrefL; the shift register is not cleared.
  The part has **no power-on reset**: after power-on the output latches hold
  unknown values until RESET goes low or each output is written. RESET (like
  REVERSE) has an internal pull-up (12.5 to 37.5 kΩ), so an undriven PB14 reads
  as RESET high.
- **RESET and the 0 words, each alone (decision 0131):** RESET low sets every
  output latch low, so all eight outputs go to VrefL (datasheet, "Power-on
  operation" and the pin table, which says RESET "fixes the output voltage to
  the lower reference level for all channels"; VERIFIED). A bias channel
  written 0 also gives VrefL (code 0, above; VERIFIED), so either step alone
  gives the same bias output. They differ in what follows. RESET does not clear
  the shift register (datasheet; VERIFIED), and each LD high loads the shift
  register into the addressed channel's latch (datasheet, "LD input";
  VERIFIED). So after RESET goes high again the outputs stay at VrefL only until
  the next LD, which latches whatever word the shift register then holds. A
  written 0 holds until the next word for that channel. Whether a word latched
  while RESET is still low reaches its output is **not known**: the pin table
  says RESET fixes the outputs, the text only that the latches turn low when
  RESET falls. The safe-state order above (PB14 low, the 0 words for channels
  2, 7 and 8, then PB14 high) leaves the bias outputs at VrefL in either case.
  On the BU2506FV, VrefL is pin 1, VSS, the lower-reference input (pin table;
  HIGH, with the part MEDIUM); the datasheet allows VrefL from 0 to 1.5 V
  (Electrical Characteristics, VrefL setting range; VERIFIED). So the bias
  outputs sit at VrefL, pin 1's voltage; what the board ties pin 1 to is not
  known (0 V likely, not checked). That VrefL on channels 2, 7 and 8 means no PA
  bias current is PROBABLE (the factory firmware writes them 0 outside
  transmit), not measured (`90-needs-hardware.md`, the SPI2 DAC row). The MUST
  above (bias 0 whenever not transmitting) stands.
- **RESET and RF out (KH1):** PB14 low puts the drive (channel 1) at VrefL
  together with the bias channels (above; VERIFIED). Whether that alone leaves
  no RF at the PA output while the FPGA's transmit enable stays set and the
  transmit stream is fed is **not known**. No source covers what AO1 controls
  in the drive stage or its polarity, the board's VrefL, or what the stages
  pass of a full-level exciter signal with the bias channels at VrefL. PB14 low
  is a step that puts the bias and the drive at VrefL, not shown to be an
  RF-off step (`90-needs-hardware.md`).
- **For the product** (safety): drive PB14 low as the first RF-section step and
  hold it as "Safe state at reset" says. The window from power-on until then
  is a known exposure: the bias outputs (channels 2, 7, 8) are unknown. A board
  pull-down on PB14 below about 1 kΩ (the datasheet's recommended value) would
  close it; whether there is one is not known (`90-needs-hardware.md`).
- **PA drive channel**: channel 1 (output AO1, address 0001; on the wire,
  after the two 0 bits, the address bits are 1, 0, 0, 0). It is the drive
  level (VERIFIED, as in the channel map above). That AO1 reaches the PA drive stage on the board is HIGH (from
  the firmware's use; not traced on the board).
- Datasheet note: its truth table (page 5) gives pin 5 as RESET and pin 6 as
  REVERSE, the reverse of its pin table (pin 5 REVERSE, pin 6 RESET, page 2).
  The levels it gives agree with the notes: RESET low resets; REVERSE low is
  MSB first. The pin numbers do not matter to the firmware.

## PTT and key inputs (HIGH)

- PH6: PTT input. PH3, PH4: CW key or paddle contacts.
- PH6 is active low: PTT pressed pulls it low (PROBABLE). A board pull-up on
  PH6 is not known, so the product enables the MCU's internal pull-up unless
  one is found. Radio checks: the level at PH6 with the PTT contact open and
  closed; the resistance of PH6 to VDD with power off (`90-needs-hardware.md`).
- RX-only firmware MUST NOT transmit on any change of these inputs.

## Keying: lines, levels and constraints

The lines and levels that put the radio in transmit, by part. A level the
stock firmware drives, with no other basis, is at most PROBABLE; what the line
does to the RF is tagged on its own.

**T/R lines** (receive levels in "Safe state at reset"):

| Line | Transmit level | Tag |
| --- | --- | --- |
| PF4 | low | PROBABLE |
| PF6 | high | PROBABLE |
| PC7 | high | PROBABLE |
| PH11 | high | PROBABLE |

- The function of each line is HYPOTHESIS. One of PC7, PF6 and PH11 is likely
  the rear SEND output; which one is open (HYPOTHESIS). Radio check: the rear
  SEND contact against each line while keying into a dummy load.

**SPI1 chain A:**
- Bit 7 (the T/R bit) set in transmit, clear in receive (PROBABLE).
- Bits 0 to 6 select the TX low-pass filter for the band (see "SPI1").
- PA10 (output enable): raising it drops all of chain A's outputs together,
  the filter relays and bit 7 (HYPOTHESIS, from the register's kind, itself
  HYPOTHESIS). Radio check: with a TX filter selected and bit 7 set, raise PA10
  and watch the relays and forward power into a dummy load.

**SPI1 chain B:**
- Front end off in transmit: the preamp and attenuator selectors at their
  transmit (off) value while transmitting, a safety constraint for the receive
  path (PROBABLE).

**SPI2 PA DAC:**
- Bias channels 2, 7 and 8 at their transmit values while transmitting, 0
  otherwise (see "SPI2"; the values are per-unit calibration).
- Bias settle time after the transmit values are written: not known. Radio
  check: drain current and bias voltage on a scope against the T/R line edges,
  keying into a dummy load.
- Drive (channel 1) to forward power, one mapping for all bands or one per
  band: a radio measurement. Radio check: forward power against the drive code
  on each band, into a dummy load.

**Safety constraints:**
- No RF drive until the T/R lines and chain A bit 7 are in transmit and the
  relays have settled; the settle time is a radio check (as above).
- No switch back to receive while RF is present: the drive goes first.
- Bias channels 2, 7 and 8 at 0 whenever not transmitting (see "SPI2").

## ADC1 metering inputs (VERIFIED pins)

| Pin | Quantity |
| --- | --- |
| PF11 | forward-power detector |
| PA6 | reflected-power detector |
| PC4 | PA supply current (Idd) |
| PB1 | PA temperature (NTC) |
| PA1_C | supply voltage (Vext) |
| PC5 | EALC |
| PA2 | ALC |

These inputs are needed for any protection (SWR, current, temperature) before
transmit is enabled. Conversion constants and detector laws are not part of
this spec; they must be established by calibration on the radio.

## Open

- OE polarity (both chains) is taken only from the power-off path; strobe and
  latch timing of the shift registers: per datasheet once the parts are
  identified on the board. The DAC's word, clock edge and load timing are from
  the BU2506FV datasheet (see "SPI2"), which holds once the part marking
  confirms it; its REVERSE strap is PROBABLE. A board pull-down on PB14 is not
  known: until PB14 is driven low the bias outputs are unknown (see "SPI2"). Chain A's latch edge and idle level are MEDIUM
  (see "SPI1") until then.
- Function of each T/R line (which is the rear SEND output), of DAC channel 5,
  of PD12, of PA12, and of PC2, PA8, PC8 and PH13 (HIS-20 in `90-needs-hardware.md`).
- Keying on the radio: the RF effect of each line, the bias and relay settle
  times, and the drive mapping per band (see "Keying").
- Pin state between reset and the product's GPIO init (and while the bootloader
  runs): the MCU pins are high-impedance. Whether board pull-ups hold PA10/PH10
  inactive and the T/R lines at RX levels is not known. New firmware SHOULD set
  these pins first in its startup.
- Safe values for the ATU latches and for DAC1 OUT1.
