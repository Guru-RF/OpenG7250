# HIS gate review 528: tb/v1.1 7a35a877..0196b58d (with 527)

Verdict: **CLEARED**, no findings. 527 F1 is closed. The range 61cadd2d..0196b58d (527 and 528) clears whole.
Cleared tb/v1.1 head: 0196b58d.

## Range
- 7a35a877 is an ancestor of origin/tb/v1.1 0196b58d. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+79 -29): testbench/trace.py, t_emu_a3.py and unit/test_emu_batch1.py.
- Saved in .work/clean-room/r528/.
- **Units:** I ran the full discover on a detached checkout of 0196b58d, since removed: 2140 tests OK.

## Scans
- Diff token scan: no hits. Message scan: "HIS 85", cited for the open question.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: four, replaced by the strict references:
  - the last command at 1012, not 1000;
  - the T/R bit's frame at 2100 as the last command;
  - exactly `t_settle` from it, 22100, passes.

  New cases cover chain A's bit 42 µs after the lines, and a T/R line off RX as a command.

## 527 F1, closed
`tr_and_frames` lists the RF-path writes by seq: each T/R line's gpio write, and each chain A frame (the last SPI1 byte before the latch's rising edge).
- **(a) T-B10-51's T/R wait** (`tr_command_and_back`) runs from the **last** write among the key's first steps that commands a candidate (a T/R line off RX, or chain A's frame with bit 7 set) to the **first** later write returning any of them (a line to RX, or bit 7 falling; a band frame with the bit already clear is no return). It is judged against `t_settle` with no tolerance. The strict side, as HIS 85 and P-SYS-8 leave the driving output open, and the same definition as fw-m4's fix.
- **(b) `settle_before_rf`'s last relay command** is the last of the band frames (low-pass bits changed), the frames with bit 7 set, and the T/R line writes off RX, before RF on, by seq.
  - Every frame with bit 7 set counts, even a re-sent one where the bit was already set. That can only move the start later and the check stricter, never looser. Accepted.

These rows now are evidence for items 2, 4 and 7 that cannot pass anything the rule would not.

## Clean-room
Judging code. No stock behaviour.
