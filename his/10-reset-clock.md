# HIS 10 — Reset and clock

**Evidence:** the application load base and the bootloader region come from the
vendor image layout as analysed in g7250-base (**rests on image analysis /
disassembly**). Emulator observation (re/emu M1/M2): both stock images run when
loaded at 0x08020000 with the vector table there.

## Units
| Unit | MCU class |
| --- | --- |
| Main | STM32H72x |
| Control | STM32H743 |

## Debug and random-number hardware

- **SWD:** PA13 (SWDIO) and PA14 (SWCLK), per the ST datasheet. The factory
  application does not reconfigure these pins (HIGH: absent from the pin map),
  so SWD stays available. Whether pads or a header are reachable on the Main
  board is not known (`90-needs-hardware.md`).
- **RNG:** both candidate parts for the Main (STM32H725xG and H735xG) have a
  true random-number generator, per the ST datasheet (HIGH for "present", since
  the exact part is MEDIUM; confirm with DBGMCU_IDCODE and the part marking).

- **IWDG:** see "Independent watchdog and its clock (HIS-13)" below.

## Main MCU, clock, supply and memory (F1-Q1, F1-Q2, F1-Q3, F1-Q6)

- **Part:** STM32H725xG or STM32H735xG (MEDIUM: the firmware analysis shows a
  device with TIM23/TIM24, UART9/USART10 and the SMPS, which only the H72x/H73x
  have; H723/H733 have no SMPS). H725 and H735 cannot be told apart from the
  firmware. Expected DEV_ID 0x483. **Package: not known.** The board uses
  PH3, PH4, PH6 and PH9–PH12 (`85-rf-control.md`, `20-power.md`), so the
  package must bond out those pins; check the ST datasheet pinout tables.
  Confirm part and package with DBGMCU_IDCODE and the marking
  (`90-needs-hardware.md`).
- **HSE:** frequency, and crystal or external clock, are not recorded until
  read from the board (decision D1); see `90-needs-hardware.md`.
- **Core supply:** the board is wired for the RM0468 supply configuration
  *SMPS supplies the LDO, SMPS output 2.5 V also available to external
  circuits* (MEDIUM: inferred from the configuration the factory image selects;
  tied to the part, since only parts with an SMPS can be wired so). Whether any
  board circuit uses the 2.5 V SMPS output is not known. The supply
  configuration (PWR_CR3) can be written only once per power-on (RM0468, PWR
  chapter, "Power supply configuration"); a configuration that does not match
  the wiring can stop the MCU, so new firmware selects this configuration and
  no other until the wiring is checked. Whether the vendor bootloader has
  already written it is not known: read it at application start
  (`90-needs-hardware.md`).
- **AXI SRAM:** 320 KiB at 0x24000000 on the units as shipped (HIGH: the
  factory application's initial stack pointer is 0x24050000, the top of
  320 KiB, so the TCM/AXI sharing option bytes leave the full 320 KiB to the
  AXI SRAM). A unit whose option bytes were changed may differ; read them in
  step 2 of `90-needs-hardware.md` (read only).

## Independent watchdog and its clock (HIS-13)

Hardware facts for a bound on how long a hang with interrupts masked can last
before the IWDG resets the Main. Sources: ST RM0468 Rev 3 (December 2021) and
the public datasheets DS13311 Rev 5 (STM32H725xE/G) and DS13312 Rev 4
(STM32H735xG), both November 2023 (VERIFIED: read in those revisions).

- **Part (F1-Q1):** unchanged, STM32H725xG or H735xG (MEDIUM). DBGMCU_IDC
  holds DEV_ID[11:0] = 0x483 for every STM32H72x and H73x, and REV_ID[15:0]
  (0x1000 = revision A, 0x1001 = revision Z) (RM0468 §65.5.7, DBGMCU_IDC,
  p3229). So the F1 step 2 read gives the silicon revision but cannot tell an
  H725 from an H735; the part marking (and its temperature-range digit) can.
- **LSI frequency (fLSI), datasheet Table 42 "LSI oscillator
  characteristics"** (DS13311 p150; DS13312 p152; the same values in both):
  | Conditions | Min | Typ | Max |
  | --- | --- | --- | --- |
  | VDD = 3.3 V, TJ = 25 °C (tested in production) | 31.4 kHz | 32 kHz | 32.6 kHz |
  | TJ = −40 to 110 °C, VDD = 1.62 to 3.6 V (by characterization) | 29.76 kHz | – | 33.6 kHz |
  | TJ = −40 to 125 °C, VDD = 1.62 to 3.6 V (by characterization) | 29.4 kHz | – | 33.6 kHz |

  The board's junction-temperature range is **not known** (it follows from
  the part's temperature-range digit and the case; the supply is inside
  1.62–3.6 V either way). The lowest frequency in the table, 29.4 kHz, holds
  for both ranges. No unit reading yet: the LSI can be measured against the
  HSI on the running radio (RM0468, RCC chapter, "Calibrating the LSI with
  the HSI", p348, which also states the LSI "has a large manufacturing process
  deviation"), or seen on the MCO2 output (§8.5.2, LSI oscillator, p324).
- **Nothing on the board feeds or trims the LSI:** it is an internal RC
  oscillator with no external input (RM0468 §8.5.2, p324); the RCC has an
  enable (LSION) and a ready flag (LSIRDY) for it in RCC_CSR (p408) and no
  trim field (HIGH: no LSI trim or calibration field in RM0468's RCC
  register descriptions). If the IWDG has been started, by hardware or
  software, the LSI is forced on and cannot be disabled (§8.5.2, p324).
- **IWDG timing:** the counter is 12 bits and counts down at fLSI divided by
  the prescaler (/4 to /256, IWDG_PR) from the reload value (IWDG_RLR); it
  resets the device at the end of count (§50.3.1, p1933; §50.4.2, p1937;
  §50.4.3, p1938). RM0468 words the end both as "reaches the end of count
  value (0x000)" (§50.3.1) and "becomes lower than 0x000" (§50.2, p1932), so a
  reload of R gives R or R+1 counter periods; IWDG_RLR refers to the datasheet
  for timeout values, and neither datasheet gives an IWDG timeout table. With
  prescaler 64 and reload 999 the longer reading is 64 × 1000 = 64000 LSI
  periods: 2.177 s at 29.4 kHz, 2.151 s at 29.76 kHz, 1.905 s at 33.6 kHz.
- **Whether the IWDG can run at the image's entry:** if the IWDG1_SW option
  bit is 0 ("controlled by hardware") the IWDG starts at power-on by itself
  (§50.3.4 "Hardware watchdog", p1934; FLASH_OPTSR_CUR bit 4, §4.9.8, p206);
  if it is 1, the IWDG runs only after software wrote the start key, and a
  running IWDG is not stopped by a jump to the application, only by a reset
  (§50.3.1, p1933; §6.7.8 "Stop mode", p276). Whether a stage before the application
  starts it is not a hardware fact (F1-Q4, below). No IWDG register reports
  whether the watchdog runs: IWDG_KR is write-only and IWDG_SR has only the
  update flags (§50.4.1–50.4.4, p1936–1939). IWDG1_SW is read in step 2 of
  `90-needs-hardware.md`, read only (no option-byte write, ever: `15-stock-recovery.md`).
- **What an image can change once it runs:** it cannot stop it ("Once
  running, the IWDG cannot be stopped", §50.3.1, p1933). It can change the
  prescaler, the reload and the window: after writing the key 0x5555 (any
  other key value, the refresh included, ends the access), and each only while
  its update flag in IWDG_SR (PVU, RVU, WVU) is clear; an update takes up to
  five cycles of the "RC 40 kHz" clock to reach the counter's domain
  (§50.3.6, p1934; §50.4.2–50.4.4, p1937–1939). A new reload value goes into
  the counter at the next refresh (key 0xAAAA) (§50.4.3, p1938) or at a window
  write (§50.3.3, p1933). Whether the counter keeps running while the core is
  halted in debug is set in the DBGMCU freeze register (§50.3.7, p1935), and
  in Stop and Standby by the IWDG_FZ_STOP and IWDG_FZ_STBY option bits
  (§50.3.5, p1934).

## State at application start (F1-Q4, open)

The vendor bootloader at 0x08000000 is not analysed and not available
(`15-stock-recovery.md`). In which state it starts the application (clocks and
PLL, VTOR, PRIMASK, caches, peripherals or interrupts left on, whether the IWDG
already runs) is **not known**. New firmware must not assume reset values; the
facts can only come from the radio (`90-needs-hardware.md`).

- **AXI SRAM over a reset without power loss:** a system reset (software reset,
  watchdog reset) does not clear SRAM: the hardware keeps AXI SRAM content
  through it (MEDIUM; ST RM0468, embedded SRAM, citation not checked; to be
  confirmed by the measurement in `90-needs-hardware.md`). AXI SRAM has a
  64-bit ECC word, so data kept over a reset must be written as whole, aligned
  64-bit words; a partial word can be lost (MEDIUM; ST AN5342, citation not
  checked; to be confirmed by the measurement in `90-needs-hardware.md`).
  Whether the stage that runs before 0x08020000 writes AXI SRAM at
  0x2401FF80–0x2401FFFF is **not known**. Measurement in
  `90-needs-hardware.md`.
- **Undefined space in a peripheral's block (decision 0129):** an access to a
  reserved area of the memory map gives a bus error, but an access to undefined
  space inside a peripheral's address block returns zeros (ST RM0468 Rev 3,
  Table 7 "Register boundary addresses", note 1, p139; VERIFIED). The PWR block
  is 0x58024800–0x58024BFF (Table 7, p134) and its registers end at offset
  0x028 (§6.8.10, PWR register map, Table 45, p294; VERIFIED), so a 32-bit
  read of 0x58024BFC (offset 0x3FC) or of 0x58024BF8 (offset 0x3F8) returns
  0 on the Main, with no bus error. That such a read has no side effect is HIGH
  (the note says only that it returns zeros). RM0468 is written for the
  H72x/H73x family, so this holds for an H725 and an H735 alike (HIGH: the note
  is family-wide; not read on a unit). What the emulator answers at either
  offset is decision 0129's and re/emu's, not part of this spec.

## Image placement (platform constraint)
- The bootloader occupies 0x08000000–0x0801FFFF and is not part of the
  application image.
- The application image is loaded at **0x08020000**, with its vector table at
  that address. Any replacement image must follow this placement.
