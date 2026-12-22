# HIS gate review 238: fw/v2-m4 275a61e5..69daadda (DL1, DRDY work guard)

Requested by openg7250 on 2026-12-22, together with review 232. One commit, 69daadda,
pushed. It is DL1's DRDY work guard, A3.10's sentence (spec ba97dbad, review 233).

## Range checks
- 275a61e5 (review 232) is an ancestor of 69daadda. The range has one commit and no merges.
  origin/fw/v2-m4 is 69daadda. Author and committer are on8st.
- Seven files changed, 134 lines in and 6 out:
  - board/app/src backstop.rs, rx.rs and wakes.rs;
  - crates/safety fpga_gate.rs;
  - crates/radio mgmt.rs and its test;
  - forbidden.rs.
- rgate-test-69daadda.log: 294 "test result: ok", FAILED 0, FULL-LINE-OK 2, ten RUN and ten
  CLIPPY-OK, "rgate: ended DONE code 0", ==COMMIT== 69daadda. Slot A 227756 (86.9 %).
- Saved for the record: .work/clean-room/r238/fw.diff and msgs.txt.

## The change
- **The guard:** DrdyHandler admits a service through fpga_gate::drdy_admit.
  - The slice is the backstop's 1 ms COUNTER, and the time is TIM6's counter in us (0 to 999).
    Neither is embassy's clock, and a pin holds that.
  - The budget is DRDY_BUDGET_US = 500 us of service per slice.
  - Past it, an edge is shed: line 10's pending bit is cleared without a serve, and
    drdy_shed is counted.
  - The stream's grid counts the missed block as a loss of B11.7 (byte 30 bit 0) at the next
    edge served.
- **Load line:** drdy_shed_ps is added. The bound goes from 1800 to 1830 and the floor from
  1720 to 1750, still inside the 2048-byte ring.
- **Host test:** normal 192 kS/s (48 services, 336 us) is never shed; a storm serves 500 us
  and sheds the rest; the next slice serves again; TIM6's wrap is handled.

## The four checks
- **Traceability:** no new hardware statement. Clearing line 10's pending bit is the EXTI
  behaviour already in HIS 80 (reviews 209 and 210). TIM6 is as in review 232.
- **Tags:** none claimed.
- **Indirect leaks:** none.
- **Safety under 0023 and 0025:** thread mode and the safety executor keep at least half of
  every millisecond against a DRDY storm. Shed samples are reported as losses, never hidden,
  and the backstop above it is unaffected.

## Scans (reviews 232 and 238)
- **Review 232's added lines:** TIM6, TIM8 (the time driver's TIM8_BRK_TIM12 vector), RCC
  (TIM6's enable), MHz and kHz (the timer clock and 1 kHz), PB14, bias, DAC, SPI6, CH394 and
  EXTI. All are RM0468 names, HIS 40, 80 and 85 names, or the project's clocks.
- **Review 238's added lines:** TIM6 and EXTI.
- **Commit messages:** the same names. TIM7 appears in 232's message only as the alternative
  to TIM6.

## Note (not a finding)
- **N1:** the guard bounds DRDY service by edges. Its check runs at each entry, so it ends a
  storm of entries. It cannot end a single service that never returns, for example a wait
  inside fpga::Bus::read.
  - emu's three snapshots put the core in EXTI15_10 at three places, the entry among them.
  - The image set with both commits should show T-B6-09 without the hang, and drdy_shed
    counted if storms remain.
  - If a hang remains with drdy_shed at 0, the site is inside one service, and that service
    needs its own bound.
  - While keyed, the backstop above covers it either way.

## Verdict
CLEARED, no findings. The cleared fw/v2-m4 head is now 69daadda, which also clears
40c3ac76 through 275a61e5 (reviews 231, 234 and 232). fw/v2-m1 may move to 69daadda, and the
image set follows.
