# HIS gate review 419: tb/v1.1 015cb818..e7d50bef

Verdict: **CLEARED**, no findings. k1 is done. h5's same-µs case and 418 N1 are closed.
Cleared tb/v1.1 head: e7d50bef.

## Range
- 015cb818 is an ancestor of origin/tb/v1.1 e7d50bef. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+117 -21):
  - testbench/t_a3_81.py and trace.py;
  - unit/test_a3_81_taken.py (new, 3 tests);
  - unit/test_rf_gone.py and unit/test_rf_off_ref.py.
- Saved in .work/clean-room/r419/.
- **Units:** I ran the full discover on a detached checkout of e7d50bef, since removed: 1988 tests OK, as tb reports.

## Scans
- Diff token scan: PA10 and "HIS 80", a cleared name and reference.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: one. fpga_tx_off's "0x01 with bit 2 clear only" becomes the transition form, with stricter new cases.

## Content
- **k1. Done.** keylog_last_taken makes (a)'s reference the last High Priority datagram taken into port 1027, from key.log hp: the radio's arrival on its own clock. It takes those up to the trial's RF off (key.log rf, else key off), not the bench's send.
  - A refused datagram never arrived (c2232be0, "in port 1027's socket"). emu confirms refused datagrams are not hp entries at all, so the last entry is the last taken. tb's refused-field branch is only a guard.
  - The send-to-delivery lag and the refused count are information, per `KEYED_TIMEOUT`, so a loaded run shows itself.
  - j3's trial 4 at `KEYED_TIMEOUT` 100 is a unit case.
- **h5's same-µs case. Closed.** Where emu's exact DAC reset is the window's end, the window now closes by that event's own seq. A PA10 rise later in the same µs counts as after RF gone, the same reading as later_in_same_us for item 4.
- **418 N1. Closed.**
  - fpga_tx_off now needs a transition: the previous 0x01 frame had bit 2 set.
  - The FPGA reference's note now names "byte 0 bit 2, going from set to clear; HIS 80, PROBABLE", so result.json keeps the strength.
- **Clean-room.** Judging code using a cleared HIS fact at its strength. No stock behaviour.
- **For j3.** With this judging, cd323efe's full T-A3-81 (j1) and then the j5 set's run decide j3, as agreed after k2.
