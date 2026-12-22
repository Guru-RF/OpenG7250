# HIS gate review 256: emu/bench 58fb76a5..1b206b80

Requested by openg7250 on 2026-12-22. Eleven commits, pushed, RE side (the emulator).

## Range checks
- 58fb76a5 (the cleared emu/bench head, review 230) is an ancestor of 1b206b80. The range has
  eleven commits and no merges. origin/emu/bench is 1b206b80. Author and committer are on8st.
- 25 files changed, 1309 lines in and 41 out, all under re/emu: docs, the bench firmware
  tests, the harness, the C# models, a platform file and the baseline checks.
- Saved for the record: .work/clean-room/r256/emu.diff and msgs.txt.

## The change
- **7631be61 and 075b4777:** the watchdog snapshot's extra expiry state.
  - A 100 us ring of PC, LR and IPSR in the last 2 ms; EXTI CPUPR1; NVIC IABR; the DRDY
    window.
  - It is taken from the watchdog's own counter in two phases. No extra timer, because a
    first version with one changed the timing.
- **f8d93297:** TIM6 and TIM7 on the own timer model. Bench tim6_test: TIM6 at 1 ms, TIM7
  one-pulse at 2 ms, and TIM6 at priority 0 preempting a 5 ms EXTI15_10.
- **a2fd7e73, 03ec8bdf, 3bb1a4f5, 589ac238 and 3514a5dc:** cpu.stall, as agreed with tb
  (review 241).
  - Thread or one handler held while interrupts run. Release by command, for_us, release_at_us
    or release_on pb14_low.
  - One arm, one stall, and refusals. Offered only per test that needs it.
  - The entry and release happen in a synced state. The loop is two branches to each other,
    because Renode slept a one-instruction branch-to-self.
- **6f5a2be7:** flash.log's fpga_bus_during, from the FPGA model's bus state at every MODER,
  ODR and BSRR write: low_held_start and low_held_end, low_breaks, bus_cycles, driven_start
  and driven_end, drive_starts. No timing change.
- **416d7cd6 and 1b206b80:** status doc counts, T-EMU-89's port, and fault_stub_check
  following 03ec8bdf (the checks replaced, not dropped).

## What crosses to the product side (as openg7250 asked me to check)
tb reads the fixture names and their fields, from FIXTURES.md, FLASH-model.md and the
endpoint.
- **cpu.stall:**
  - Its arguments and record speak in bench terms: on_hp (the image's read of a 1027
    datagram), pb14_low ("the PA DAC reset line, HIS 85"), and fpga_cmds_after_pb14 and
    fpga_reads_after_pb14 (the FPGA model's command counts by code, 0x04 for reads).
  - The stub field gives the emulator's own stub address, an emulator fact, not hardware.
  - Every name is cleared: PB14 and the PA DAC (HIS 85, in the product spec's Table A3-6b),
    the FPGA's 0x04 (HIS 80), and the CH394's RECV command (HIS 40).
- **fpga_bus_during:** CMD (PE8), STB (PE9) and PE0 to PE10 are HIS 80's names. The field
  describes the model's pin state, not a stock sequence.
- **No stock behaviour** is in the product-facing docs. I searched the docs and harness diff
  for stock, V1.0.1, V2.0.1 and factory, and found none.
- **One commit message (f8d93297)** says that the stock V1.0.1 Main's literal pools hold
  TIM6's and TIM7's base addresses, as the reason ON8ST's stock check covers the change. That
  is an RE-side note in an emu/bench commit message. It does not enter FIXTURES.md, the
  endpoint or tb. It must stay out of any product-side text.

## The four checks
- **Traceability:** the emulator's models use RM0468 register names (TIM6 and TIM7,
  EXTI_CPUPR1 at 0x58000088, NVIC IABR, RCC) and its own memory (the stub at 0x0FFF0800).
  These are public MCU facts and emulator facts, on the RE side.
- **Tags:** none claimed.
- **Indirect leaks:** none into the product side. Review 230's N1 still holds for the larger
  snapshot: a snapshot of a stock image (its ring of PCs as well now) stays RE side.
- **Safety under 0023 and 0025:** emulator-only.
  - Whole smoke at 1b206b80 ALL PASS (self-check 71 pass, 0 fail, the usual 3 skips;
    T-EMU-89 to -91 in the list; T-EMU-61 5 of 5).
  - ON8ST's stock check: stock V1.0.1 Main on 58fb76a5 and 1b206b80, with the snapshot off
    and on, gives the same rate steps, frames, DRDY and 0x04 reads at 4000 a second, and the
    same 7 frame kinds.
  - rx_fixtures x10 gave 6, 9 and 10 of 10, the known load flake.

## Scans
- **Token scan of the added lines:** TIM2, TIM6, TIM7, EXTI, PB14 and pb14, PE0, PE8, PE9,
  PE10, BSRR, RCC, DAC, CH394, HIS 85, NVIC and EXTI addresses, the stub address, and in the
  RE-only fake bench PH3, PH6, PC0 and PB15. All are RM0468 names, cleared HIS names, or
  emulator internals under re/emu.
- **Commit-message scan:** the same, plus net_test's own flash addresses (0x08020330,
  0x0802033C, 0x08020952: emu's bench firmware, not stock) and the stock note above.

## Verdict
CLEARED, no findings. The cleared emu/bench head is now 1b206b80. Review 250's N1 is closed:
T-B5-22 results read from fpga_bus_during count from now on.
