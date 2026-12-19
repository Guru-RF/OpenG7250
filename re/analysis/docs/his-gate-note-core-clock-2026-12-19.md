# HIS gate note: the allowed core clock of the Main MCU (2026-12-19)

Asked by openg7250 for fw-m4. The firmware runs the core at 64 MHz on the internal oscillator,
with no PLL. On the emulator, at 192 ksps, the DRDY service takes about half the CPU, and the keyed
DUC handling does not keep up. The question is what the HIS allows for a faster core clock.

Cleared HIS base: his/next 40d38eb1. This note does not change the HIS. Rows marked "HIS change"
are proposals for the his/next owner.

Tags: **HIS** means the statement is in the cleared HIS with its tag. **MCU** means a public ST
fact (RM0468 or the part's datasheet), which is admissible like the public MCU facts cleared in
review 21. "Citation not checked" means it was read from memory of the ST documents, not from a
copy here. The firmware must check those against RM0468 and the datasheet before relying on them.

## 1. May the core run from the internal oscillator through the PLL?

- **Yes, as an MCU fact.**
  - Reset clock: HSI at 64 MHz (MCU, cleared in review 21).
  - On the H72x/H73x, HSI, CSI or HSE can each be the PLL source (MCU, RM0468 RCC chapter,
    citation not checked: MEDIUM).
- **Nothing in the cleared HIS forbids it.** The board does not come into it: HSI and the PLL are
  inside the MCU, so no crystal is needed (HIGH).
- **Start state (F1-Q4, open in HIS 10 and HIS 90).** It is not known whether the vendor
  bootloader leaves a PLL running or the system clock on another source. The firmware must not
  assume reset values.
  - Before it changes a PLL, it should switch the system clock to HSI and stop that PLL. This is
    the general RM0468 rule that a PLL cannot be changed while it is on (MCU, MEDIUM).
- **Accuracy.** A PLL fed by HSI is only as accurate as HSI. HSI is factory-trimmed and drifts
  with temperature (MCU, datasheet, citation not checked: MEDIUM).
  - Any timing tolerance the spec sets, such as the 1 % of 0139, rests on HSI accuracy already at
    64 MHz. Adding the PLL does not change that.
  - Whether HSI is close enough on this board is a measurement on the radio.

## 2. Up to what frequency on this board?

- **Part.** HIS 10 gives the part as STM32H725xG or H735xG (MEDIUM). The package and the
  temperature grade are not known (HIS 90, F1-Q1).
- **Top frequency (MCU, citation not checked: MEDIUM).**
  - The H72x/H73x family is rated "up to 550 MHz". The top step is allowed only at the highest
    voltage scale (VOS0), and it needs the CPU_FREQ_BOOST option bit.
  - Without that bit, the limit is lower (520 MHz, from memory).
  - The temperature grade of the exact part may lower the limit further.
- **Option bytes.** Writing option bytes is excluded (HIS 15, decision 0024, stock firmware stays
  reinstallable).
  - The firmware may read CPU_FREQ_BOOST but must never set it.
  - The bit's state on the units is not known. It is part of the option-byte read in HIS 90
    step 2 (read only).
  - HIS change: review 2 already asked HIS 10 to say this. HIS 10 at 40d38eb1 still does not.
- **What the board allows:** until the part marking and the option bytes are read, the gate can
  pass only the following as safe:
  - any clock up to the limit for the part's grade **without** the boost bit, at the voltage scale
    the datasheet requires for that clock;
  - limited further by the supply configuration in section 3;
  - and by the bounds in section 5.

  The exact figure comes from the datasheet of the part once it is identified.

## 3. Voltage scaling and supply (LDO or SMPS)

- **HIS 10 (MEDIUM):** the board is wired for the RM0468 configuration "SMPS supplies the LDO,
  SMPS output 2.5 V also available to external circuits". PWR_CR3 can be written only once per
  power-on, and new firmware selects this configuration and no other until the wiring is checked.
  This already answers "LDO or SMPS": keep this configuration and do not switch to another.
- **Voltage scaling (MCU, citation not checked: MEDIUM):**
  - VOS is set in PWR_D3CR after the supply configuration.
  - Which VOS levels are allowed depends on the supply configuration. RM0468's PWR chapter has a
    table of supported configurations, and VOS0 is not available in every one.
  - The firmware must check that the table allows VOS0 (or the VOS it needs) with "SMPS supplies
    the LDO" before it raises the clock.
  - The voltage must be raised **before** the clock goes up, and the clock lowered **before** the
    voltage goes down (RM0468, MEDIUM).
- **Not known (HIS 90, F1-Q3):**
  - whether the vendor bootloader has already written PWR_CR3 (read it at start, as HIS 10 says);
  - whether any board circuit uses the 2.5 V SMPS output.

  Both need the board: the SMPS and LDO pins (VLXSMPS, VFBSMPS, VCAP) from a board photo, then
  the start-state read.
- **The rail feeding the MCU:** HIS 20 gives the PMIC's DCDC1 at 3.3 V as likely the MCU supply
  (MEDIUM). A higher core clock draws more current from it. Its current rating comes from the
  PMIC datasheet together with the board wiring, which is not in the HIS: board check.

## 4. Flash wait states at that clock

- **MCU fact (RM0468, embedded flash chapter, table of recommended wait states and programming
  delay, citation not checked: MEDIUM).** The wait states (FLASH_ACR LATENCY) and WRHIGHFREQ
  depend on the AXI clock and the voltage scale, not on the core clock directly.
- **Order (MCU, MEDIUM).** Set them for the new frequency before raising it, and lower them only
  after the frequency has come down.
- The values must be read from the table for the AXI clock and VOS chosen. They are not a board
  fact, and the HIS has nothing to add here.
- Review 21 already cleared FLASH_ACR wait states as a public MCU fact.
- WRHIGHFREQ also matters for the flash work of 0061 and 0065 (programming delay). The flash
  timing tests should run again at the new clock.

## 5. What else bounds it

- **Boot-stage pin timing (A3.6, 20 µs; 0045):**
  - The spec requires the RF control pins of HIS 85 to be safe within 20 µs of the first
    instruction at 0x08020000, "before any other initialisation (clocks beyond the reset clock …)".
  - So the PLL comes after the safe state. The 20 µs run on the reset clock (HSI, or whatever the
    bootloader left, F1-Q4) whatever core clock is chosen later. A faster core does not bound
    them, and must not move ahead of them.
  - The 20 µs after a fault (A3.6 "Unexpected stop") run at the running clock. A faster clock only
    helps them.
- **Peripheral kernel clocks:** raising the core clock with the same bus dividers raises every
  kernel and bus clock under it. Each must stay within its HIS bound:
  - SPI6 to the CH394, P-NET-1 about 17 MHz (HIS 40, MEDIUM);
  - the SPI2 link to the bias DAC, about 6.1 MHz (HIS 85, MEDIUM);
  - SPI1 and the FPGA bus per HIS 80 and HIS 85;
  - the ADC clock per the MCU datasheet.

  The dividers must be set so that each stays at or below its HIS value. A higher core clock is
  not a reason to raise any of them.
- **Thermal:** the HIS has no fact on the Main board's cooling or the MCU's junction temperature
  in the case. It is not known; it needs the radio, with the MCU temperature (its internal sensor)
  read over a long keyed run. Until then, the lowest clock that meets the load is the safe choice.
- **EMC and receive:** the HIS has no fact on how the core clock and its harmonics couple into the
  receive path. It is not known; it needs the radio, with a receive noise-floor comparison at
  64 MHz and at the new clock across the bands. This is a product acceptance check, not a reason
  to hold back the emulator work.
- **Timing on the emulator:** the emulator does not model the clock tree's effect on speed in a
  way a count can rest on. Any gain shown there is evidence for the design only. The load figures
  of B2.3, 0054 and 0141 must be shown again at the new clock, on the emulator, and on the radio
  when it is available.

## 6. The crystal frequency (D1)

- The HIS has no HSE frequency (HIS 10; HIS 90 HSE row: "the crystal or oscillator marking near
  OSC_IN/OSC_OUT, from a board photo").
- The RE side has no board photo and no schematic that shows it.
- Under D1 the gate passes no value from any other source, and no hint of one. It stays open until
  a board photo or a schematic shows it.
- Section 1 is why fw-m4 does not need it: the PLL can run from HSI.

## Summary

| Question | Cleared HIS answers | Needs a board check | Needs the radio |
|---|---|---|---|
| PLL from HSI | nothing forbids it; start state unknown (F1-Q4) | — | start-state read (F1-Q4) |
| Top frequency | part H725xG or H735xG (MEDIUM) | part marking and grade; CPU_FREQ_BOOST read (option bytes, read only) | — |
| Supply, VOS | SMPS supplies LDO, 2.5 V out (MEDIUM); write PWR_CR3 once, this value | SMPS and LDO pins; use of the 2.5 V output | PWR_CR3 at start |
| Flash wait states | nothing needed (public MCU fact) | — | — |
| Boot 20 µs | not bounded by the core clock (spec A3.6) | — | — |
| Peripheral clocks | HIS 40, 80, 85 bounds | — | — |
| Thermal, EMC | not known | — | yes |
| Crystal | not known (D1) | marking from a board photo | — |

HIS changes proposed for the his/next owner:

- HIS 10: the CPU_FREQ_BOOST line asked for in review 2.
- HIS 10: one line stating that the PLL may run from HSI with no HSE, tagged MCU fact (MEDIUM
  until RM0468 is cited with a page).
