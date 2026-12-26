# HIS gate review 380: spec/draft 0e5656bc..9e6b6b85, and fw-m4's point 4

Verdict: **CLEARED**, no findings. My checks (f) and (g) of 27 Dec are recorded. My word on point 4 is below.
Cleared spec/draft head: 9e6b6b85.

## Range
- 0e5656bc is an ancestor of origin/spec/draft 9e6b6b85. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+12 -3): analysis/r1.0-pr-checklist.md (section 5) and analysis/release-notes-r1.0-draft.md (section 6).
- Saved in .work/clean-room/r380/.
- openg7250 reports ff, lint 0 of 609 and scan clean.

## Scans
- Diff token scan: no hits. Message scan: PA10, a cleared HIS name.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
- **(f)** Checklist section 5's TX lock audit item is reopened. Section 13's cd9a22ac row is incomplete, with emu's T-A3-81 finding of 83 to 87 of 100. The fix and the audit correction lie with fw-m4.
- **(g)** Release notes section 6 has an open item: no radio keying with an image from fw/v2-m1 cd9a22ac on until the unkey order fix is gate-cleared.
  - This is written unconditionally. That is stricter than my (g), which allowed ON8ST to accept the swap on the reserved bench if every bad case had RF gone first. Stricter is the safe side, and ON8ST can still ease it.
  - It cites "the gate", which is right: it is the gate's condition, and ON8ST's word is pending.
- **Clean-room.** Status text in bench terms. No stock behaviour, no new hardware fact.

## Point 4: A3.9a item 4 against HIS 85's safe state, for a reassert while pins are out
**My word: they do not conflict, and item 4's order applies to the reassert.**

- **What HIS 85 fixes.** "Safe state at reset" fixes one order only: PB14 low is "the first RF-section step, before any other RF-section pin". The rest of the table gives each pin's safe level and nothing else:
  - the T/R lines at RX levels;
  - PA10 high until a frame with bit 7 clear is latched;
  - PH10 high until a known frame is latched;
  - the ATU strobes inactive.

  The HIS sets no order between the T/R lines and the output enables. So "PB14 first, then the output enables" goes beyond the HIS in its second half: it is a firmware choice, not a hardware requirement.
- **What A3.9a item 4 fixes** (spec 3f96443e). RF off, RF gone, then SEND released (PF6, PC7, PH11 until P-SYS-8), then the T/R relay and chain A in a later write. That keeps HIS 85's own concern too, "no switch back to receive while RF is present" (HIS 85; A3.9a item 1).
- **Both can hold at once:** PB14 first, then the T/R lines to RX, then PA10 and the chain A frame, then chain B and the rest. That is exactly ALL_BACK's order since cd9a22ac. A reassert while pins are out leaves a state that may be TX, so it is an unkey in substance and item 4 governs it. The boot's apply_at_reset leaves a reset state where no SEND has been asserted, so item 4 does not bind it, and keeping PB14 first there is all the HIS needs.
- **One point for spec, not the gate: the RF-gone wait in an unexpected path.**
  - Item 4 also puts "RF gone" (`t_rf_off`, or a reading below `P_rf_off`) before SEND's release.
  - A reassert on an unexpected path may not be able to wait. The A3.6 stall backstop is the spec's precedent: PB14 low at once, without the RF-gone wait.
  - Whether a reassert while pins are out must wait for RF gone before the T/R lines, or may act at once like the backstop with PB14 already low, is spec's to state. Either way, the order PB14, then T/R, then PA10 and chain A holds.
- **The hw.trace seq question** (write order or logger order) is emu's. If seq turns out to be the logger's order, emu's counts and tb's later_in_same_us (review 373) both need to be read again. I will check that when emu answers.
