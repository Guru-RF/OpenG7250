# HIS gate review 268: fw/v2-m4 6d5b7890..dedd9601 (every HAL interrupt at its layout priority)

Requested by openg7250 on 2026-12-23. One commit, dedd9601, pushed. It is fw-m4's fix for the
arm refusal that remained on 6d5b7890, and it takes my point from review 265.

## Cause
- The vendored HAL's dma init enables every DMA1 and DMA2 stream, every BDMA channel and the
  MDMA vectors, at Config's dma_, bdma_ and mdma_interrupt_priority.
- Their defaults are P0, and only bdma had been set to P1. So DMA1_STREAM0 (interrupt 11)
  and the others stood at priority byte 0 beside TIM6.
- The per-roll read-back raised INTERNAL_ERROR irq-priority, the safe side, and every arm was
  refused.

## Range checks
- 6d5b7890 (the cleared fw/v2-m4 head, review 261) is an ancestor of dedd9601. The range has
  one commit and no merges. origin/fw/v2-m4 is dedd9601. Author and committer are on8st.
- Two files changed, 154 lines in and 7 out: board/app/src/main.rs and
  crates/layout/tests/forbidden.rs.
- rgate-test-dedd9601.log: 294 "test result: ok", FAILED 0, FULL-LINE-OK 2, ten RUN and ten
  CLIPPY-OK, "rgate: ended DONE code 0", ==COMMIT== dedd9601. Slot A 228972. No runtime code
  beyond Config values and the order.
- Saved for the record: .work/clean-room/r268/fw.diff, msgs.txt and main.rs (at dedd9601).

## The change
- **clock_config:** sets dma_ and mdma_interrupt_priority to P1 beside bdma's, so the HAL
  writes the layout byte as it enables each vector.
- **main.rs, in this order (lines 773 to 808 at dedd9601):**
  1. embassy_stm32::init;
  2. the UNUSED_EXTI mask (review 261);
  3. EXTI15_10 P1, TIM8_BRK_TIM12 P1 (the gp16 time driver's TIM12) and CEC P6;
  4. interrupts enabled, once;
  5. backstop::start (TIM6 at P0), cw_timer::start (TIM7 at P2), then SAFETY_EXECUTOR.start on
     CEC.
- **every_dma_vector_the_hal_enables_gets_the_layout_priority_from_config:**
  - every enable in the HAL's dma init follows its set_priority_with_cs;
  - every Config *_interrupt_priority field is classified (bdma, dma and mdma on chip; gpdma
    not on the H725), and each on-chip one is set to P1 in clock_config;
  - the board's own priorities come before the one interrupts enable.
- **every_interrupt_the_vendored_hal_can_enable_is_covered_or_never_reached (my point from
  review 265):**
  - It scans every vendored embassy-stm32 source file for an NVIC call: enable() on an
    interrupt, unpend(), set_priority or NVIC::unmask.
  - Each file found must be either "reached and covered" or "never reached":
    - reached and covered: exti/mod.rs (masked, review 261), dma/dma_bdma.rs (Config P1) and
      time_driver/gp16.rs (TIM12 at P1);
    - never reached: 36 files whose module the board never names, plus gpdma and the LPTIM
      time driver, which are compiled out.
  - A new file fails the build until it is classified.
  - The board names only 13 embassy_stm32 modules plus Peri and Config, by path, with no
    grouped import that could hide one. Every never-reached module is checked not to be among
    them.
  - The board's own enables are exactly TIM6 and TIM7.
  - CEC's P6 is set before SAFETY_EXECUTOR.start, which unmasks it.
  - Each check was mutation-checked, two mutations each.

## The four checks
- **Traceability:** no hardware statement. The interrupt names and priorities are RM0468, PAC
  and HAL facts, and the layout is the one from reviews 232 and 242.
- **Tags:** none claimed.
- **Indirect leaks:** none.
- **Safety under 0023 and 0025:**
  - The backstop is alone at priority 0 again.
  - The per-roll read-back stays as the run-time net.
  - A HAL change that adds an enable now fails the build, before a set is built.

## Scans
- **Token scan of the added lines:** interrupt, DMA and timer names (DMA1, BDMA, MDMA, TIM8,
  TIM12, EXTI, CEC, NVIC). All are RM0468 and PAC names.
- **Commit-message scan:** the same names.

## Verdict
CLEARED, no findings. The cleared fw/v2-m4 head is now dedd9601. The keyed rows need its image
set before they count.
