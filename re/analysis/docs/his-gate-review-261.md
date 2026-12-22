# HIS gate review 261: fw/v2-m4 eec20e76..6d5b7890 (unused EXTI vectors masked)

Requested by openg7250 on 2026-12-22. One commit, 6d5b7890, pushed. It fixes the arm refusal
seen on every keyed run since 78191b7b.

## Cause (fw-m4, confirmed on emu)
- The vendored embassy-stm32 init enables every EXTI vector (ISER only, with no priority).
- The firmware set EXTI15_10 to P1, but never touched EXTI0 to EXTI4 or EXTI9_5, so their
  priority bytes stayed 0, beside TIM6.
- irq_priorities_check (275a61e5, per roll since 423ab3e1) therefore raised INTERNAL_ERROR
  irq-priority (19, class 2) at roll 2, about 2.4 s after start, and every arm after it was
  refused.
- The check did its job: it turned a broken priority layout into a fault, the safe side. My
  reviews 232 and 240 checked the layout against what the board set, but not against what the
  HAL enables on its own. That gap is now closed by a build check.

## Range checks
- eec20e76 (the cleared fw/v2-m4 head, review 257) is an ancestor of 6d5b7890. The range has
  one commit and no merges. origin/fw/v2-m4 is 6d5b7890. Author and committer are on8st.
- Two files changed, 76 lines in and 1 out: board/app/src/main.rs and
  crates/layout/tests/forbidden.rs.
- rgate-test-6d5b7890.log: 294 "test result: ok", FAILED 0, FULL-LINE-OK 2, ten RUN and ten
  CLIPPY-OK, "rgate: ended DONE code 0", ==COMMIT== 6d5b7890. Slot A 229004 (87.4 %, +32).
- Saved for the record: .work/clean-room/r261/fw.diff and msgs.txt.

## The change
- **UNUSED_EXTI:** a compile-time ICER0 mask of EXTI0 to EXTI4 and EXTI9_5, each asserted
  below 32. It is written once, right after embassy_stm32::init and before interrupts are
  enabled. EXTI15_10 stays at P1, and irq_priorities_check is unchanged.
- **Build check every_exti_vector_the_hal_enables_is_masked_or_has_its_layout_priority:**
  - it reads the vendored HAL's foreach_exti_irq arms; each must be on the H725 list or the
    not-on-chip list, so a new name fails until it is classified;
  - every on-chip vector but EXTI15_10 must be in UNUSED_EXTI;
  - the order init, mask, interrupts enabled and the P1 setting is pinned, with exactly one
    ICER0 write.
- **T-A3-58's token scan** gets one exception: exactly the three lines naming EXTI3, EXTI4 and
  EXTI9_5 as u32 in main.rs. Masking names no pin and configures no line. The assertion is
  otherwise unchanged.

## Is anything masked that the board uses?
I searched the board code at 6d5b7890 for every EXTI use. Only EXTI15_10 is handled
(ExtiEnter, DrdyHandler, Ch394IntHandler, ExtiLeave). The only lines configured are DRDY's line
10 (fpga.rs) and the CH394 INT#'s line 13 (net.rs). No ExtiInput or handler exists for lines 0
to 9.

Masking EXTI9_5 and EXTI3 and EXTI4 also fits T-A3-58's purpose: those lines would carry the
local inputs (PH3, PH4, PH6) that the firmware ignores (decision 0030).

## The four checks
- **Traceability:** no new hardware statement. The EXTI vector numbers are RM0468 and PAC
  facts. EXTI15_10, line 10 and line 13 are as cleared in HIS 80 and HIS 40.
- **Tags:** none claimed.
- **Indirect leaks:** none.
- **Safety under 0023 and 0025:** fewer enabled interrupts, the layout check kept, and the
  backstop alone at priority 0 again. The refusal it cures was on the safe side.

## Scans
- **Token scan of the added lines:** EXTI vector names (EXTI0 to EXTI4, EXTI9_5, EXTI15_10)
  and PH3, PH4 and PH6 in the T-A3-58 list. All are cleared or RM0468 names.
- **Commit-message scan:** the same names.

## Verdict
CLEARED, no findings. The cleared fw/v2-m4 head is now 6d5b7890. The keyed rows on emu need a
new image set with it before they count.
