# HIS gate review 328: tb/v1.1 f3f6235f..a3ab9df5

Requested by openg7250 on 2026-12-25. One pushed commit on the product side (the bench):
T-B6-09 after emu's r3 kd read. That read showed no image stall: the row's 30 s emulated budget
ran out in the 192 sub-run.

## Range checks
- f3f6235f, the cleared tb head, is an ancestor of a3ab9df5. origin/tb/v1.1 is a3ab9df5.
- There is one commit and no merges. Author and committer are on8st.
- 6 files changed, 278 lines in and 12 out:
  - t_radio_bodies.py and t_m3_atu.py;
  - catalogue build.py and catalogue.json;
  - units test_b6_09_settle.py (new) and test_radio_bodies.py.
- Saved for the record: .work/clean-room/r328/diff.txt and msgs.txt.

## Clean-room scan
- The diff and messages have no scan hits, and no hits for "stock", "V1.0.1", "V2.0.1" or
  "factory".
- The STREAM_STATUS DDC0 byte (bit 7 running, reason 16 "held until safe") is spec's B6 and 0144
  layout, not an emulator internal.

## Content
- **Before each arm.** Every armed session goes through `armed_at`, the sub-run and the keyed
  part alike.
  - It sends the set-up with DDC0 at R and run = 1.
  - Through `Owner.setup(before_arm=...)`, it waits up to 1 s of radio time for DDC0 packets and
    STREAM_STATUS DDC0 0x80 (running, reason 0), before the arm.
  - If that does not come, it is a fail naming the last reason, and there is no arm.

  This puts 0144's rule into practice: the rate is set unarmed, because a DDC0 frame sent while
  armed is held until safe. A stream that does not start at an unarmed rate is fairly an image
  verdict.
- **Before each armed session's stop.** A TX_ARM 0 write, then up to 1 s for TX_ARM_STATE [3:0]
  = 0 and DDC0's reason not 16. This is a check, so the next session's rate is never asked while
  armed.
- **The budget.**
  - The catalogue's timeout_s is 180 for T-B6-09, against about 80 s needed for four rates.
  - Before each session, the radio time used plus `b6_09_cost` plus a 5 s margin is compared
    with 180.
  - A session that does not fit is a part with `no_pass`, worded as "a bench limit, no verdict on
    the image". It is not a runner timeout error, and not a pass.
- **The units.** There are 13 new tests in test_b6_09_settle, including that each armed session
  is disarmed before the next. The removed assert (`armed_owner` in src) is replaced by stricter
  ones: `armed_at` in src, `armed_owner` not in src, and the disarm order.
- **The model run.** openg7250 reports my3ei6x4: unlocked pass in 29.6 s, with streaming before
  the arm and the disarm before the stop at 48, 96 and 192; locked pass, with the armed sub-run a
  part; settle pass. I did not rerun it.
- No judging rule of the row changes: the marks, the window and the losses stay as in 300 and
  319. Only the preconditions and the budget change.

## Verdict
CLEARED, no findings. The cleared tb head becomes a3ab9df5.
