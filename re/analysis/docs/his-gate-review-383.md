# HIS gate review 383: spec/draft 3ebdd170..11402423 (with 382)

Verdict: **CLEARED**, no findings. 382 F1 and F2 are closed. With 383, the range 9e6b6b85..11402423 is cleared. One note (N1): the new order for the unexpected stop is a firmware duty the image does not meet yet.
Cleared spec/draft head: 11402423.

## Range
- 3ebdd170 is an ancestor of origin/spec/draft 11402423. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+10 -5): spec/network-interface.md (A3.6) and spec/CHANGELOG.md.
- Saved in .work/clean-room/r383/.
- openg7250 reports ff, lint 0 of 609, trace 0 and scan clean.

## Scans
- Diff token scan: HIS 85, PB14 and PA10, all cleared. The one [HIS] tag left now covers only "PB14 first".
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
- **382 F1. Closed.** At the start, "[HIS] HIS 85's reset rule holds (PB14 first); the order of the other pins there is the firmware's own", untagged. That matches HIS 85 "Safe state at reset". The CHANGELOG is in step.
- **382 F2. Closed.**
  - The run-time order after RF gone now excepts the unexpected stop (A3.6 "Unexpected stop of the firmware", 0075), "which sets the pins within 20 µs without that wait".
  - Inside those 20 µs it still writes the three lines before PA10, in a later write.
  - The backstop is untouched; it moves no pin.
  - The two rules no longer contradict each other.
- **Spec's choice to keep the order in the stop.** I prefer it kept, as spec chose. It costs a few writes inside a straight-line path that has 20 µs. It also releases SEND before chain A's outputs in the one case where RF may still be present, which is the order HIS 85's concern favours. I see no reason to leave it free.
- **Clean-room.** Our own rules on our own pin order, with the HIS tag now exact. No stock behaviour, no new hardware fact.

## Note
- **N1. The stop's order is a new firmware duty, and the image does not meet it today.**
  - In fw/v2-m4 07d02618, board/common/src/stop.rs puts the pins safe through `crate::safe::apply_at_reset()`, the reset-time code. That code writes one step per port from safe_state's RESET_PLAN.
  - The plan's port order is PB14's port first, then the ports of the output enables (safe_state.rs: "PB14 … first, then the output enables (PA10, PH10)"), pinned by the test `pa_dac_reset_first_then_the_output_enables_his_85_s1`.
  - So on the unexpected stop, PA10 is written before PF6 and PC7. PH11 is written in the same port H write as PH10.
  - **That is lawful at the start** under the corrected text, where the order is free. **It is not lawful on the stop** under 383.
  - **Fix (fw-m4):** give the stop path the order PB14, then the T/R lines (PF4, PF6, PC7, PH11), then PA10 in a later write.
    - One way is a port order B, F, C, H, A. PH10 rides with PH11, which is harmless, since chain B is not in the order rule.
    - Another is a separate stop plan.
    - The reset can share either one, because the start's order is free.
  - **Keep the 20 µs bound:** check-safe-margin.py must still bound the path.
  - **Test it:** a host or layout test pinning the stop's order, and the unexpected-stop row (T-A3-62) judging it on the emulator with store-exact events only (check (e) of 27 Dec).
  - **Track it:** until it is done, spec's checklist should list it as open next to the reopened TX lock audit item.
