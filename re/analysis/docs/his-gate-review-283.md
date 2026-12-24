# HIS gate review 283: emu/bench b0d1b9ee..83699d52

Requested by openg7250 on 2026-12-24. Eight commits, pushed, RE side (the emulator). It
answers review 281's N1 (on the emulator side) and N2.

## Range checks
- b0d1b9ee (the cleared emu/bench head, review 281) is an ancestor of 83699d52. The range has
  eight commits and no merges. origin/emu/bench is 83699d52. Author and committer are on8st.
- 13 files changed, 321 lines in and 26 out, all under re/emu: docs, the bench firmware's
  tim6_test, the harness, run_info, the C# models, a new baseline check, the smoke and the
  fake bench.
- Saved for the record: .work/clean-room/r283/diff.txt and msgs.txt.

## The change
- **e33e9f74 (281 N1):** every program_word entry carries start_seen, as a top-level field of
  the entry. It is false when the word was programmed again at the last ended word's address,
  or when the controller gives no address; its counts and first_bus_event_us then cover
  nothing. Otherwise it is true. FLASH-model.md says so. The fake bench's T-EMU-27 checks
  true for a fresh word and false for the same word programmed again.
- **7c0fe8a0 and a3a218e1:** tim6_test's CNT row. TIM6 CNT is read live against TIM2's 1 MHz
  count around a short busy span at 8 phases of the period, pair by pair within 2. Each pair
  is printed. CLOCKS-model.md records that emulated time moves in steps (about 8 us here) on
  every timer alike.
- **2584df90, b6cff4c6, 97d45952, e597e486 and 83699d52:** probe v2 and its check.
  - The sampler runs at 1.37 ms, so a 1 ms period is not read at one phase.
  - G7250_IRQ_PROBE_WORDS reads up to 8 aligned RAM words. Their addresses come with the run,
    never from the emulator's code.
  - Exception-56 returns are counted with EXTI lines 10 and 13 pending, by the IPSR at the
    interrupt-end hook, because this Renode passes no exception number.
  - Each bucket carries core_mips.
  - G7250_WALL_FACTOR raises the runner's host-time cap. run_info marks it "diagnostics, not a
    counted run".
  - irq_probe_check is in the smoke at [2zz3]. G7250_FAKEBENCH_WAIT_AFTER is for that check
    only. The status doc's step count is 77.

## start_seen against tb d4883c61 (openg7250 asked)
tb's start_unseen() is true when `e.get("start_seen") is False`, or when the same is set inside
fpga_bus_during. e33e9f74 writes start_seen at the entry's top level, true or false, on every
program_word entry, including those with fpga_bus_during null. So:
- the entry-level branch catches every false;
- a true word is judged as before;
- the doubled-write case and the no-address case both become a part in T-B5-22, never a pass.

281 N1 is closed on both sides.

## 281 N2 (the smoke on a normal host)
- At 83699d52 (1 h 57 min, load 45 falling to 15), the checks that failed under load at
  b0d1b9ee pass:
  - the full self-check run: 71 pass, 0 fail, 3 skip, including T-EMU-38, -75, -85 and -86
    (T-EMU-30 is part of that run);
  - rcc_ccip;
  - sock_diag;
  - T-EMU-61 5 of 5;
  - the new probe check, the step-count check and all 8 tim6_test rows.
- **T-EMU-75, -85 and -86** failed only in the smoke's first self-check, at load 45, and
  passed in the full run.
- **rx_fixtures** is the known host-timed load flake, seen already in review 256 (6, 9 and 10
  of 10). It gave 10 of 10 in openg7250's separate runs.
- **Decision:** 281 N2 is settled for every check it named.
- **N1 below** is for duc_fifo, which was not in 281's list.

## Notes
- **N1 (duc_fifo).** The empty log is read as load, but it is a new failure here, not one
  from 281's list. Before a DUC FIFO row (T-B10-55 to -57) counts on this head, duc_fifo
  should pass once on a normal host, or its empty log should be shown to be the host.
- **N2 (the probe's words).** G7250_IRQ_PROBE_WORDS takes addresses from the run. From the
  product image's symbols, the files may go to fw-m4, as 281 N3 says. On a stock image the
  addresses and values are stock RAM content and stay RE side, like the snapshot (review 230
  N1).
- **N3 (G7250_WALL_FACTOR).** It is marked in run-info as not a counted run, as
  G7250_TIME_SCALE and the break symbols are. A count's run-info must not carry it, and I will
  read that at the count's review.

## The four checks
- **Traceability:** RM0468 and Arm registers (EXTI_CPUPR1, NVIC IABR1, TIM2 and TIM6 CNT,
  DWT CYCCNT, VTOR), the RAM range, and emulator facts (the time step, Renode's hooks). Public
  MCU facts and emulator facts, on the RE side.
- **Tags:** none claimed.
- **Indirect leaks:** none to the product side. Only start_seen reaches tb, a bench field. No
  stock, V1.0.1, V2.0.1 or factory text is in the diff or the messages.
- **Safety under 0023 and 0025:** emulator only. The probe and the wall factor are off by
  default and never in a counted run.
  - openg7250 reports the stock check: the stock image gives the same FPGA frames at all four
    rates on b0d1b9ee, on 83699d52, and on 83699d52 with the probe on.
  - rx_fixtures gave 10 of 10 after the change and with the probe on, and 6 of 10 before.

## Scans
- **Token scan of the added lines:** TIM2, TIM6, EXTI15_10, EXTI lines 10 and 13, the RM0468
  and Arm addresses above, the RAM range, and the self-check's own lane settings (log ring
  0x2401E700, port base). All are public MCU names, cleared HIS names, or emulator internals
  under re/emu.
- **Commit-message scan:** TIM2, TIM6, EXTI and DRDY as above.

## Verdict
CLEARED, no findings. 281 N1 is closed on both sides, and 281 N2 is settled. N1 asks for
duc_fifo once on a normal host before DUC FIFO rows count. The cleared emu/bench head is now
83699d52.
