# HIS gate review 232: fw/v2-m4 dd920ac1..275a61e5 (KH1 fix)

Requested by openg7250 on 2026-12-22. One commit, 275a61e5, pushed. It fixes review 231's F1
and N1 on my design (the check in its own 1 ms timer interrupt above EXTI15_10, with its own
clock) and the conditions of my priority view. It is built against spec ba97dbad and 8eb6a537
(reviews 233 and 236).

## Range checks
- dd920ac1 (reviewed in 234) is an ancestor of 275a61e5. The range has one commit and no
  merges. origin/fw/v2-m4 is now at 69daadda (review 238), which contains 275a61e5. Author and
  committer are on8st.
- Seven files changed, 240 lines in and 65 out: board/app/src backstop.rs, main.rs and p2.rs;
  crates/safety backstop.rs, fault.rs and logring.rs; forbidden.rs.
- rgate-test-275a61e5.log: 294 "test result: ok", FAILED 0, FULL-LINE-OK 2, ten RUN and ten
  CLIPPY-OK, "rgate: ended DONE code 0", ==COMMIT== 275a61e5. Slot A 227372 (86.7 %).
- Saved for the record: .work/clean-room/r232/fw.diff and msgs.txt.

## Against the conditions

| Condition | In 275a61e5 | Met |
|---|---|---|
| Check in its own timer interrupt above EXTI15_10 (spec A3.6, ba97dbad) | TIM6_DAC at priority 0; TIM6 at PSC 63 and ARR 999 on the 64 MHz APB1 timer clock gives 1 kHz | yes |
| The backstop alone at 0; EXTI15_10, the time driver and SPI6's BDMA at 1; the safety executor below | set in main.rs; CEC stays at 6; irq_priorities_check reads back every enabled line and raises INTERNAL_ERROR irq-priority for another line at 0 | yes |
| Its own clock, never embassy's | COUNTER is incremented only in on_tick; the stamps are COUNTER reads; stalled() compares on it; a pin keeps now() out | yes |
| F1: action by 20 ms at every phase | trip at more than 19 ticks, so the action comes 19 to 20 ms after the event; the host test steps the event across the 1 ms grid in 37 us steps, for both triggers, at KEYED_TIMEOUT 100 and 500 | yes |
| N1: keyed_or_keying | stamp_key's keyed argument | yes |
| Point (3): stop_with safe from any preemption point | the stop opens the ring fresh, as the fault entry does; logring host test: a thread push cut at each word (0 to 39) at several fills, then the backstop's line, and the next start finds the ring kept, in sequence, with the stop line last | yes |
| LD section masks priority 0 | pa_dac's mark check and LD under interrupt::free (PRIMASK) | yes |
| ISR work bounded | on_tick: the flag clear, the step, four atomic reads and the compare; on a trip, the mark, PB14 and the stop | yes |

No new hardware statement. TIM6, NVIC priorities and the APB1 timer clock are public RM0468
and Arm facts, and the project's own clock set-up. PB14 is as cleared.

## The four checks
- **Traceability:** as above.
- **Tags:** none claimed.
- **Indirect leaks:** none.
- **Safety under 0023 and 0025:** the backstop now holds in the DRDY livelock emu found, and
  meets A3.6's 20 ms bound at every phase.

## Note (not a finding)
- **N1:** irq_priorities_check runs once, at the net loop's second pass. A line enabled
  later, after that pass, is not read back. Today every line is set up before the check.
  If one is ever enabled late, move the check or repeat it.

## Verdict
CLEARED, no findings. Review 231's F1 and N1 are closed. With review 234, the commits from
40c3ac76 to 275a61e5 are now all cleared.
