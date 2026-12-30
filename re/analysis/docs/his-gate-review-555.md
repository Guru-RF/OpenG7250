# HIS gate review 555: tb/v1.1 88781b55..a258d715 (552 N1, spec 9686ae02 imported, T-A3-82 (f) at the stated floor)

Verdict: **CLEARED**, no findings. 552 N1 is closed. Cleared tb/v1.1 head: a258d715.

## Range
- 88781b55 (cleared in 554) is an ancestor of origin/tb/v1.1 a258d715. Three commits, no merges: f86fa763, 74d22ace, a258d715.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+182 -20):
  - t_rx_loss.py, t_a3_82.py and their units;
  - catalogue build.py, catalogue.json and catalogue.md;
  - the imported spec files.
- Units: 2175 OK, run by the gate on a detached worktree at a258d715.
- Saved in .work/clean-room/r555/.

## Scans
- Diff token scan: TIM6 and EXTI15_10 in t_a3_82.py's comments and labels, as before. The one other hit is the catalogue's sha256_of_inputs line. Message scan: TIM6.
- stock, V1.0.1, V2.0.1, factory: 0. **Removed asserts:** none. The 20 removed lines are the replaced constant, the early return, and the catalogue's rebuilt lines.

## Content
- **f86fa763 (552 N1):** `ConsoleWindow.__exit__` now reads and records the window when the row raises too, then lets the raise go on.
  - It skips only a Skip or Blocked raised before any check (the count of checks unchanged since entry).
  - A console unreadable after the raise is named in the notes, and the row's own raise is kept.
  - Units cover both paths.
- **74d22ace:** spec 9686ae02 is imported. Every imported file is byte-equal to spec/draft 9686ae02: CHANGELOG.md, network-interface.md, register-map.yaml, r1.0-pr-checklist.md and radio-day-checklist.md. Spec is cleared to 9686ae02 (553).
  - T-A3-83 is classed as an emulator row (target emulator, needs console.log), blocked until emu's time-base fixture.
  - The catalogue is rebuilt, and no other row's text changed.
- **a258d715:** case (f) holds the core `duty_us = 1111 × (1 − share)` of each period, with share the parameter `a3_82_floor_share`.
  - The default is 16.3 %, so 930 of 1111. That is the lower of fw-m4's two stated floors: TIM6 line 16.3 %, CYCCNT line 16.8 %, with 900 µs entries and the radio factor 3/2 stated, not measured.
  - The share is named in the case label and the share line, and clamped to 0 to 1.
  - The load precondition (546 F1: held_share at least 0.75) still holds at 930 of 1111, which is about 0.84.

  This is my condition (4) of 31 Dec: the safety reactions are shown at the share the firmware states, not at 19 %.

## Clean-room
Test code and an import of cleared spec text. No stock behaviour.
