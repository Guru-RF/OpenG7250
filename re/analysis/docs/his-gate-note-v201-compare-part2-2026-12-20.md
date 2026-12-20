# HIS gate note: V2.0.1 RE compare, part 2 (core clock, crystal, TX write per DRDY), 2026-12-20

- From: openg7250-emu, on the same basis as part 1: the stock images V1.0.1 and V2.0.1, disassembled, with no radio.
- Cleared HIS base: his/next 72c99f8b.
- Rules applied:
  - D1: crystal frequencies come only from the board or a schematic.
  - Stock clock values must never pass, nor any hint of them (his-f1-f2-answers.md stays RE-side).
  - Stock behaviour never passes.
  - Review 12: a fact whose only basis is stock use is at most PROBABLE.
- Verdict: **nothing from part 2 enters the HIS.** No HIS change.

## Q1: may the HSE and core-clock lines enter HIS 10 as PROBABLE?

**No. D1 and the stock-clock rule keep both on the RE side.**

### "Runs the HSE as a crystal oscillator (not bypass) and is built for a 25 MHz HSE"

- This is the frequency and the kind of the HSE.
- HIS 10 keeps both "not recorded" until they are read from the board (D1).
- A PROBABLE tag does not lift D1. D1 is a rule about the source, not about the tag.
- The stock firmware's HAL constant and its HSEON/HSEBYP setting are what it was built for, not a reading of the board.
- They stay in the emulator's .private and RE notes.
- The board read in HIS 90 (the crystal's marking, or a probe) is the only route into HIS 10.

### "Runs the core at 550 MHz (VOS0, flash latency 3, AHB and APB at half)"

- These are the stock firmware's chosen clock values.
- They do not pass at any tag, and neither do their derived figures: the HSE range implied by M 2 and the input range, and the bus frequencies.
- The product side already has what it needs from public facts, in the gate's core clock note of 2026-12-19:
  - the PLL from HSI;
  - the top frequency by part and grade from RM0468 and the datasheet;
  - VOS and wait states from RM0468's tables.
- A stock figure would only steer that choice. It would also hint at the part's grade, which HIS 10 keeps open.
- The grade comes from the part marking, or from the device's own ID registers read at run time. Those are public methods, and the core clock note covers them. It does not come from what the stock firmware runs.

### The supply call

- The SMPS, LDO and 2.5 V supply call agrees with HIS 10 as it stands. Nothing changes.
- The agreement is not a new source and gives no new tag.

## Item 2: the TX write per DRDY

Agreed: all three points are stock behaviour, and they stay RE-side:

- at most one TX sample per DRDY, before the RX read;
- no RX read in transmit without full duplex;
- 40 DRDYs skipped after the pulse pair.

They confirm that F4-Q8 (HIS 90, cleared in review 186) is a real open point. No HIS change, and nothing goes into the F4-Q8 row.

## The emulator

- The clock model's 25 MHz hseHz default stays a model parameter, as CLOCKS-model.md and ADC-model.md say (reviews 183 and its addendum).
- Its value must not be described anywhere as the board's.

## Next (emu's plan: which TX table is I)

- That is fine as RE work.
- A result could pass at most as "I/Q order on 0x03 most likely …" PROBABLE, rests on disassembly, like the byte order in part 1, and only if it is about the FPGA's input, not the stock firmware's tables.
- The table contents, scaling and how they are filled stay RE-side.
- The radio check of the I/Q order stays the proof.
