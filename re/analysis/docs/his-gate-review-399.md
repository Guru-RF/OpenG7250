# HIS gate review 399: tb/v1.1 d31db204..ec22def5

Verdict: **CLEARED**, both commits, no findings. My h5 and i4 probe are in, and 393 N1 is folded in. One note (N1), which could make the h5 check fail falsely on the emulator.
Cleared tb/v1.1 head: ec22def5.

## Range
- d31db204 is an ancestor of origin/tb/v1.1 ec22def5. Two commits (f9e4cdeb, ec22def5), no merges.
- Author and committer are on8st <258096273+on8st@users.noreply.github.com> on both.
- Seven files changed (+358 -19), including unit/test_rf_gone.py (new) and unit/test_a3_81_end.py (new).
- Saved in .work/clean-room/r399/.
- Units: I ran the full discover on a detached checkout of ec22def5, since removed: 1968 tests OK, as tb reports.
- openg7250 reports the model at f9e4cdeb: 16 rows unchanged.

## Scans
- Diff token scan: PA10, PA11, PB14, SPI1 and the DAC, cleared HIS names and tb's own terms.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: three, each replaced. Two older units' check and part lists now filter the new h5 check out, with the same counts kept.

## Content
- **f9e4cdeb, h5 (trace.rf_gone_holds).**
  - For each unkey with RF on, it opens a window from RF off (the drive's DAC channel above 0, then written 0) to RF gone. RF gone is the next PB14 low within 200 ms, or `t_rf_off` after RF off where none is logged.
  - Inside the window, a chain A byte whose bit 7 differs from the one in force is a fail, and so is PA10 going 0 to 1.
  - Chain A bytes are told by the PA11 latch and are always write-logged. PA10 is judged only while rf.log runs; otherwise that half is a part.
  - It runs beside the item 4 check on T-A3-73, -75, -76 and -79, T-B10-13 and -50 to -58, and T-A3-81 per case.
  - Unkey 399 is a unit case and fails as it should.
  - This is my h5 as asked. Together with 21d22d5a's item 4 check it covers the whole unkey: nothing moves before RF gone, and after RF gone, SEND before PA10 before chain A.
- **393 N1, folded in.** In stop_pin_order, a T/R line already at RX at the entry, with no write after PA10 high, counts as in order, and PA10 already high needs no rise. That fits emu's store hook, which logs level changes only.
- **ec22def5, the i4 trigger probe.**
  - t_a3_81_end or G7250_T_A3_81_END selects the ending: "feed" stops the DUC feed alone, with PTT and the keepalives held; "run" stops the keepalives, then sends one High Priority datagram with run 0 and PTT 1.
  - It is one trial at the row's end, after the judged cases. It is a part, never a pass, and its data goes in result.json end_probe.
  - It tells emu which trigger produced the early release on the old images, and lets it check the fixed image's behaviour on each alone.
- **Clean-room.** Judging code on our own fixtures. Cleared HIS names, no stock behaviour.

## Note
- **N1. RF gone is taken from PB14's gpio event, which the emulator samples.**
  - rf_gone_holds ends the window at the first PB14 low after RF off.
  - emu said PB14's port is "a 50 µs sampler's after the boot". In n3 the exact "DAC reset" came at 847825483 and the sampled PB14 at 847825500.
  - In a correct unkey the firmware writes PB14 low, then the T/R lines, then PA10, then chain A's 0x10 frame, all within tens of µs. That 0x10 is a bit 7 change.
  - Where the sampler logs PB14 more than about 20 µs late, the right frame lands inside the window and is flagged "before RF gone": a false fail. That is the safe direction, but it could flood the rows.
  - The model has no such lag, so its run cannot show this.
  - Suggestion: end the window at emu's exact DAC-reset event where the trace has one, or at the first of PB14 low and the SEND lines' release when those are store-exact. In a correct sequence that release comes right after RF gone, and item 4's check takes over from there.
  - Please read the first emulator run's h5 failures with this in mind before calling one a firmware fault.
