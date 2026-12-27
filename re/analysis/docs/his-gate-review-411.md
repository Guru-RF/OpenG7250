# HIS gate review 411: tb/v1.1 1144499a..dc5afd49

Verdict: **270e6532 cleared; dc5afd49 held, one finding (F1).** The cleared tb/v1.1 head stays 1144499a. 270e6532 joins it once dc5afd49's finding is resolved.

## Range
- 1144499a is an ancestor of origin/tb/v1.1 dc5afd49. Two commits, no merges.
- Author and committer are on8st <258096273+on8st@users.noreply.github.com> on both.
- **270e6532** imports spec 654ad96f. tb's product/spec tree equals 654ad96f's, tree for tree, and that is cleared in 405. The catalogue is rebuilt.
- **dc5afd49** changes t_0142.py, t_radio_bodies.py, unit/test_0142.py and unit/test_share_info.py (new, 2 tests).
- Saved in .work/clean-room/r411/.
- **Units:** I ran the full discover on a detached checkout of dc5afd49, since removed: 1978 tests OK, as tb reports.

## Scans
- Diff token scan: outside the import, only the catalogue. Message scan: PA10, a cleared HIS name, in the imported text.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: one, in test_0142. The share check's failure in pause_marks is no longer present, as 654ad96f intends for T-B10-55.

## Content
- **T-B10-55's 192 ksps half (pause_marks)** is now judged by the marks alone (judge_marks with no share). share_info records the share lost as information, with T-B6-09's 18 % named.
  - That is exactly spec 654ad96f's T-B10-55 row, as cleared in 405.
  - tb's note that the share check also caught "too few packets stepping by 1" beside the armed stream is right too: that is the share's other face.
- **The runs without a DUC stream, and unkeyed and unarmed beside one** (T-B10-56, -57), keep the share. See F1 for the unarmed case.

## Finding
- **F1. T-B6-09's armed sub-run at 192 ksps drops the share, but T-B6-09's own row still applies it.**
  - In t_radio_bodies.py, T-B6-09 now passes no share to marked_loss when `mode == "armed"`.
  - T-B6-09's row at 654ad96f reads: 48 and 96 ksps "with no DUC I&Q stream, and unkeyed beside the owner's DUC I&Q stream in two sub-runs: TX not armed … and TX armed and unkeyed …; 192 ksps (and 384 if offered) **the same**, judged by the marks …; with no skip without the bit and no counter rise without a skip, **and the loss stays within the share** A3.10's budget leaves … at most 18 %".
  - Read as written, the share applies to the armed sub-run at 192 as well.
  - 654ad96f changed only T-B10-55's row. Its sentence that "T-B6-09's 18 % share is for DDC0 with no DUC stream" states spec's intent, but it is not in T-B6-09's row. So T-B6-09 is now judged more weakly than its row says.
  - The fix belongs to spec. T-B6-09's row should say the share applies only with no DUC stream, and settle the unarmed-beside sub-run too. tb keeps the share there; spec's "for DDC0 with no DUC stream" would drop it, while B10.7 item 3, where 1029 is read only to the header unarmed, may favour keeping it.
  - Once that row says so, dc5afd49 is right as it stands.
  - Until then, hold dc5afd49. Alternatively, split it so that T-B10-55's part, which the row already backs, clears now.
- **Clean-room.** Judging code and an imported spec. No stock behaviour.
