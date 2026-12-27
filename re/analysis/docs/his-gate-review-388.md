# HIS gate review 388: tb/v1.1 d9f8a062..156c5172

Verdict: **CLEARED**, no findings. Every caller of send_line_changes takes the shape it asks for, as I said I would check (386).
Cleared tb/v1.1 head: 156c5172.

## Range
- d9f8a062 is an ancestor of origin/tb/v1.1 156c5172. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+15 -1): testbench/t_emu_a3.py (send_asserts) and unit/test_trace_seq.py.
- Saved in .work/clean-room/r388/.
- Units: I ran the full discover on a detached checkout of 156c5172, since removed: 1938 tests OK, as tb reports.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
- **The fix.** send_asserts now takes the first two fields of each entry, so it accepts both (t, v) and send_line_changes(with_seq)'s (t, v, seq).
- **The new unit test** runs T-A3-76's judging (send_asserts, band_change_order_lines, keys_reached) on a trace that carries seq.
- **Every caller of send_line_changes,** read at 156c5172:

  | Caller | with_seq | Unpacks | Right? |
  |---|---|---|---|
  | t_a3_81.py:118 | no | (t, v) | yes |
  | t_b10_more.py:1664 (send_changes) | no | returns (t, v) | yes |
  | t_emu_a3.py:986 (send_release) | no | (t, v) | yes |
  | t_emu_a3.py:1005 (release_seq) | yes | (t, v, q) | yes |
  | t_emu_a3.py:1378 (T-A3-76), passed to band_change_order_lines | yes | length-checked | yes |
  | the same list, passed to send_asserts | yes | now the first two fields | fixed here |
  | trace.py:451 | no | (t, v) | yes |

- **My own miss.** 8352d389 (review 373) brought in the 3-tuples, and I cleared it without catching that send_asserts received the same list. The bench error found it, not my review. Checking every caller of a changed return shape is now part of how I read such a change.
- **Model S flaky.** The model drops a key by its bounded wait before the T/R line leaves RX, so no tr 0 lands in the window, and key_windows reads it as "never", a fail. That is a false fail, the safe direction, and tb's next commit has the model note key_refused. I will check that the drop class then covers a refusal before the T/R line moves.
- **Clean-room.** Bench code. No stock behaviour, no hardware fact.
