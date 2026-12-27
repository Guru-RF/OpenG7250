# HIS gate review 422: tb/v1.1 dbf8d49c..a431b19e

Verdict: **CLEARED**, no findings. Information only.
Cleared tb/v1.1 head: a431b19e.

## Range
- dbf8d49c is an ancestor of origin/tb/v1.1 a431b19e. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+19 -19): testbench/t_rx_loss.py and unit/test_b11_18_diag.py.
- Saved in .work/clean-room/r422/.
- **Units:** I ran the full discover on a detached checkout of a431b19e, since removed: 1991 tests OK, as tb reports.

## Scans
- Diff token scan: no hits. Message scan: "EXTI", tb's term for the interrupt controller.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: two, each replaced.
  - The detail assert now uses emu's real field form.
  - The IMR1 assert becomes an assertNotIn, since that part is dropped.

## Content
- **T-B11-18's diagnostic lines** now read emu's drdy_late fields: t_us, edge_t_us, delay_us, edges_missed, pc_edge and pc_read.
  - Edges missed are summed, and the entries are named as those over DrdyLateLimitUs.
  - The IMR1 part is dropped, because those writes are not in hw.trace.
  - The diff adds no ctx.check, part or no_pass that judges. The lines stay information, and no verdict changes.
- **Clean-room.** Diagnostic text on our own fixtures. No stock behaviour.
