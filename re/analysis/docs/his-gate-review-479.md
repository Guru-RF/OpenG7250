# HIS gate review 479: tb/v1.1 22c6f122..9b9c7002

Verdict: **CLEARED**, no findings, one note (N1, the answer to tb's question).
Cleared tb/v1.1 head: 9b9c7002.

## Range
- 22c6f122 (cleared in 477) is an ancestor of origin/tb/v1.1 9b9c7002. Two commits (7eed41be, 9b9c7002), no merges.
- Author and committer are on8st <258096273+on8st@users.noreply.github.com> on both.
- Saved in .work/clean-room/r479/.
- **Units:** I ran the full discover on a detached checkout of 9b9c7002, since removed: 2058 tests OK.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0. The scan shows only the catalogue hash.
- Removed asserts: none.

## Content
- **7eed41be.** tb's product/spec tree is 29615508, identical to spec/draft e8b0eaed's (cleared in 476). eab90671's row paraphrases (478) follow in tb's next import.
- **9b9c7002.** `judge_marks` has a new `to_session_end` mode, used by `marked_loss` (T-B6-09 at 192 and 384 ksps, T-B10-55 at 192) and `pause_marks`.
  - Where the status list runs to the session's stop, a skip with no status packet after it in the list is set apart from the bit's rule as information ("counted and not marked", B11.7). It is still counted in `rx_lost` and in the share.
  - Every other skip keeps the rule.
  - That is B11.7 as 476 states it.
  - The emu path's last packet is now the stop reply's `t_us`, the radio time.

## Note, answering tb's question
- **N1. Use net.log, not the row's own list, for "the session's last status packet".** B11.7's exception is for a loss after the last status packet the radio sent in that session. The row's list holds only the status packets the bench read. In T-B6-09's armed sub-run the bench disarms between its last read and the stop, so a status packet sent in that gap is not in the list. A skip before such a packet would then be set apart, and a mark the radio owed would be excused. That is the lenient side.
  - **Where net.log is offered (the emulator):** take the session's last status packet from net.log: the last High Priority status sent to that session's host port before the stop's reply. Set apart only skips after it.
  - **Where it is not (the model):** the model's list is its own complete record, so the list may stand. Name which source was used in the detail.
  - **Where neither is complete:** end the judged list at the bench's last read (the disarm). A skip between that and the stop is a part (not judged), not information.
- Next commit. RX-loss marks, not keying, so not blocking.

## Clean-room
Judging code and the spec import. No stock behaviour.
