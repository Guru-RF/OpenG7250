# HIS gate review 507: tb/v1.1 0a5aab3f..9ad45f2a (HIS-07's wait on the emulator, and 506 N1)

Verdict: **CLEARED**, no findings. 506 N1 is closed.
Cleared tb/v1.1 head: 9ad45f2a.

## Range
- 0a5aab3f (cleared in 506) is an ancestor of origin/tb/v1.1 9ad45f2a. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Five files changed (+145 -12).
- Saved in .work/clean-room/r507/.
- **Units:** I ran the full discover on a detached checkout of 9ad45f2a, since removed: 2125 tests OK.

## Scans
- Diff token scan: no hits. Message scan: "HIS-07".
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: one made stricter ("settle end" becomes "the settle's end from the last relay command"), with a new case for the last command inside the settle.

## Content
- **p_rf2_recommand** (a param or env, default 1): at 0, tb's simulated set on the emulator carries P-RF-2's re-command byte as 0 (`t_settle` unchanged), and it is cleared at the row's end.
  - fw-m4 confirmed the image reads the byte from the stored set, and no build has P-RF-2 built in.
  - So the HIS-07 wait (75fc30f7, A3.9a item 4) can be shown on the emulator.
- **T-B10-51's PTT case, `tr_back_check`:** after a key given up inside the settle, the T/R relay moves back only after `t_settle` from its own command (rf.log tr lines, else chain A's T/R bit).
  - At 0 it is judged once GET_CALIBRATION reads the byte back as 0. Any other value is a part with `no_pass`.
  - At 1 it is information, since a re-command is allowed then.
  - So the wait is judged only where the radio's own set forbids a re-command, and the set is read back, not assumed.
- **506 N1, closed:**
  - T-B10-32's key counts the settle from the last relay command inside it, with the detail naming how many commands;
  - the TX_STATE-push fallback is named as reading longer.

**For bd62ce68's evidence:** the T-B10-51 PTT case with p_rf2_recommand 0, judged (the byte read back 0), is the emulator row for the HIS-07 wait that I asked fw-m4 for.

## Clean-room
Judging code. P-RF-2 is Table P-1's product parameter. No stock behaviour.
