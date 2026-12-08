# HIS gate review 21 — clean-room check of the F1 test image (fw/v2-m1)

Asked by openg7250 on 2026-12-08. Two questions:
1. Does the range carry any hardware fact beyond the cleared HIS at his/next
   0fee9341?
2. Does the image do only what HIS 90 step 4 allows: the safe state, PH9
   high, the debug console TX, no other pin, and no flash or supply write?

- **Range 1:** fw/v2-m1 `9b9011f..418ba77`, one commit, 418ba776. It adds
  `board/f1` (Cargo.toml, build.rs, memory.x, main.rs),
  `crates/safety/src/f1.rs`, build.sh and `docs/radio-day-build.md` section 5.
- **Range 2:** 21f55588, on top of 418ba77. It changes build.sh and
  `docs/radio-day-build.md` section 2.

Both commits have the on8st noreply address as author and committer.

The image also runs board code that the range does not change. I read that
code at 418ba77 so that I could answer question 2: `board/common` `safe.rs`,
`console.rs`, `start_state.rs`, `stop.rs`, `wdg.rs`, `lib.rs` (`early_init`),
and `crates/safety/src/safe_state.rs`.

## Question 1: hardware facts — CLEARED

| Statement | Source | Result |
| --- | --- | --- |
| USART1 TX on PB6, AF7; PB7 is RX | HIS 90 step 4 (VERIFIED) | in HIS |
| PH9 high from reset (power hold) | HIS 90 step 4; HIS 20 (HYPOTHESIS, carried) | in HIS |
| the safe-state pins and levels | HIS 85 "Safe state at reset" | in HIS |
| written from 0x08020000, sector 1 only, no mass erase, sector 0 read back before and after | HIS 90 step 4; HIS 10 | in HIS |
| the start-state registers (PWR_CR3, RCC_CR, CFGR, CSR, VTOR, PRIMASK, CCR, NVIC_ISER, IWDG) | HIS 90 F1-Q3 and F1-Q4 | in HIS (RCC_CSR and RCC_RSR are MCU registers) |
| AXI SRAM at 0x24000000; the kept block at 0x2401FF80 | MCU memory map; HIS 90 AXI SRAM row | MCU fact and HIS |
| register addresses, FLASH_ACR wait states, HSI 64 MHz, IWDG keys | RM0468, ARMv7-M | public MCU facts |
| 115200 8N1 | "this firmware's choice" (console.rs) | ours; the receiver is our own adapter |

- The image reads CHIPV nowhere, as `docs/radio-day-build.md` says.
- 21f55588 is a build-folder marker, `measurement_build: true`, and has no
  hardware in it.
- There is no stock behaviour in either range: no sequence, timing or value
  that stock chose.

Nit N2: the fixture values in `f1.rs`'s test (PWR_CR3 0x46, RCC_CR
0x03000025, RSR 0x00fe0000, IWDG PR 4, the NVIC words) check the format only.
Some of them equal RM0468 reset values and the rest are made up. A comment
that says "format fixture, not an expected start state" would keep anyone
from reading them as a known F1 result. No change is needed for the gate.

## Question 2: what the image does, against HIS 90 step 4

**Pins.** The image drives `SAFE_STATE` (`__pre_init`; `early_init`;
`apply()` once a second if `holds()` fails) and PB6 (`console::init`).
Nothing else.
- Every driven row is in the HIS 85 "Safe state at reset" table:
  - PB14 low first, then PA10 and PH10 high;
  - the T/R lines at their RX levels;
  - PD12 low;
  - PD13, PG2 and PG5 high;
  - PB5 low (CH394 in reset) and PB10 low (codec in reset);
  - PD5 as an input with pull-up (idle, never low);
  - PH9 high.
- PA4, PA11, PA12, PH12, the ADC inputs and the FPGA bus are
  `LeaveUntouched`.
- PB7 is not touched.
- The fault and panic path (`stop`) drives the same reset-time pins.

**Flash.** The image has no erase or program path. `clocks_hsi` sets the
FLASH_ACR wait states, which is an access setting and not a write to flash
content.

**Supply.** The image reads PWR_CR3 and writes no PWR register.

**Clocks and watchdog.**
- The clock change is RCC only: SYSCLK to HSI, prescalers at /1, and the
  USART1 kernel clock.
- The IWDG gets only the reload key, every 10 ms and in the console wait. It
  is never started (`wdg::start` is not called).
- Interrupts stay masked from `early_init` onwards.

**Reads.** RCC_RSR is read without being cleared. The start state is
captured before `early_init`. `__pre_init` changes only AHB4ENR and the GPIO
registers, which is none of the reported values.

**VTOR.** `cortex-m-rt` is a direct dependency only of `board/f1`, without
`set-vtor`. `g7250-board` does not depend on it. So a build of `g7250-f1` on
its own does not pull the workspace feature in, and the test fixes this in
the TOML.

### Finding

**W1 (the vendor's vectors stay live longer than they need to).** Without
`set-vtor`, VTOR keeps the vendor bootloader's table through `__pre_init`,
the RAM set-up of `cortex-m-rt`, the capture, and up to the write in `main`.
PRIMASK stays as the bootloader left it until `early_init`. That is unknown
(F1-Q3), and a running SysTick is a plausible case.
- An interrupt or a fault in that window runs vendor code inside the test
  image. That code can move a pin or write RAM that the image has just set
  up.
- The boot stage has the same exposure only for the few instructions before
  its reset handler writes VTOR.
- The pins come back: `early_init` re-applies the safe state without the TX
  path pins, and the first full `holds()` check comes only after about one
  second plus the start lines. In that time a TX path pin moved by vendor code
  (PA10, the T/R lines, PB14) is not put back.
- The image never keys and there is no drive, so this is not a TX risk. It is
  still a gap against "holds the safe state", and it is cheap to close.

Proposed fix, either of these:
- (a) In `__pre_init`, after `apply_at_reset`, read VTOR and PRIMASK into a
  NOLOAD (`.uninit`) static, then `cpsid i` and write VTOR to 0x08020000.
  `main` reports the saved values. This adds a few instructions to the path
  that `check-safe-margin.py` bounds.
- (b) Keep the code, and call `safe::apply()` (the full table, TX path pins
  included) right after `early_init`. The image has no TX path check, so the
  reason for leaving those pins in A3.6b does not hold here. Accept the window
  of a few tens of µs as a residual, and say so in section 5.

(b) is the smaller change. (a) also closes the window.

Nit N1: section 5 says "what the vendor bootloader left ... read before
anything is changed". `__pre_init` has already enabled the GPIO clocks and
set the pins by then. "Before anything reported is changed" is exact.

## Verdict

- **Range 1 (fw/v2-m1 9b9011f..418ba77): CLEARED** for hardware facts.
- **Range 2 (21f55588): CLEARED.**
- **HIS 90 step 4:**
  - The image drives only the HIS 85 safe state, PH9 and PB6 TX, and writes
    no flash and no supply register.
  - **W1 should be fixed before the F1 drill**, with (a) or (b). It does not
    block the clean-room clearance.

## W1, N1, N2 diff check — fw/v2-m1 5f2b29d (on 21f55588)

`git diff 21f55588 5f2b29d`: `board/f1/Cargo.toml` (comment), `board/f1/src/main.rs`,
`crates/safety/src/f1.rs`, `docs/radio-day-build.md` section 5. One commit, 5f2b29d7, with the
on8st noreply address as author and committer.

- **W1 done, option (a), with (b) as well.**
  - `__pre_init` applies the safe state first. In the same straight-line asm block it then:
    - reads PRIMASK (`mrs`) and turns interrupts off (`cpsid i`);
    - reads VTOR and writes 0x08020000 to it, followed by `dsb` and `isb`;
    - stores VTOR and PRIMASK into an 8-aligned `.uninit` static as one 64-bit `strd`. That is
      one whole ECC word, so the store never reads uninitialised SRAM.
  - The RAM set-up of `cortex-m-rt` does not clear `.uninit.*`.
  - `main` reports the saved values.
  - From `cpsid i` on, no interrupt can reach the vendor table, and a fault goes to the
    image's own A3.6 vectors.
  - The order keeps the safe state first, so the 20 µs bound of the safe-state path is not
    lengthened.
  - `safe::apply()` follows `early_init`, so the TX path pins come back at once and not after
    about a second.
- **N1 done.** Section 5 and the doc comments now say "before anything it reports is changed".
  Section 5 also gives the order: safe state, save, mask, VTOR, then the rest.
- **N2 done.** The fixture is marked "format only, no hardware fact and no expected reading".
- **No new fact.** 0xE000ED08 (VTOR), `strd`, and the 64-bit ECC word of AXI SRAM are ARMv7-M
  and RM0468 facts. The image range and the table address are the cleared HIS 90 step 4 ones.
  There is no stock behaviour.
- **No new pin and no new write.** The only new store goes to the image's own RAM.

Residual, no change needed: the safe-state code itself (at most 20 µs) still runs under the
vendor's VTOR and PRIMASK. Masking before it would lose the PRIMASK reading, and the safe state
must come first. Section 5's "from there on" states this correctly.

Condition, which is fw's: `build.sh` at 5f2b29d passes `check-safe-margin.py` on
`out/f1/g7250-f1.elf`, with the new instructions in the bounded path.

**CLEARED** at 5f2b29d for HIS 90 step 4 (W1, N1, N2).
