# HIS gate review 421: tb/v1.1 e7d50bef..dbf8d49c

Verdict: **CLEARED**, no findings. Information only.
Cleared tb/v1.1 head: dbf8d49c.

## Range
- e7d50bef is an ancestor of origin/tb/v1.1 dbf8d49c. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+125 -1):
  - testbench/t_rx_loss.py and t_a3_81.py;
  - unit/test_b11_18_diag.py (new, 3 tests);
  - unit/test_a3_81_taken.py.
- Saved in .work/clean-room/r421/.
- **Units:** I ran the full discover on a detached checkout of dbf8d49c, since removed: 1991 tests OK, as tb reports.

## Scans
- Diff token scan: no hits. Message scan: "EXTI", the MCU's interrupt controller in tb's own term.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
- **T-B11-18** keeps each forced case's window in radio time. Where rx_late or rx_lost rose past the forced count, it writes an "information (not judged)" line with the counts, up to 8 hw.trace drdy_late entries in the window, and EXTI IMR1 writes where logged.
  - Every new ctx.check is information, True. No verdict changes.
  - It serves the open question on T-B11-18's two extra rx_late (420).
- **T-A3-81 (a)'s lag line** now says "refused datagrams not counted: key.log lists taken datagrams only", in line with emu's word in 419.
- **Clean-room.** Diagnostic text on our own fixtures. No stock behaviour.
- **tb's known follow-up:** emu's real field names (drdy_late's edge_t_us and delay_us), and the IMR1 writes living in a separate diagnostics file. Until then the new lines may show fewer entries than exist. That is cosmetic, since they judge nothing.
