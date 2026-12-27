# HIS gate review 480: tb/v1.1 9b9c7002..5179cf8d (with 479)

Verdict: **CLEARED**, no findings. 479 N1 is closed.
Cleared tb/v1.1 head: 5179cf8d.

## Range
- 9b9c7002 is an ancestor of origin/tb/v1.1 5179cf8d. Two commits (1a753d85, 5179cf8d), no merges.
- Author and committer are on8st <258096273+on8st@users.noreply.github.com> on both.
- Saved in .work/clean-room/r480/.
- **Units:** I ran the full discover on a detached checkout of 5179cf8d, since removed: 2065 tests OK.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0. The scan shows only the catalogue hash.
- Removed asserts: two, both kept stricter.
  - `skips_marked`'s tail mark is now None (not judged), not False.
  - The information line now also names its source, net.log.

## Content
- **1a753d85.** tb's product/spec tree is d4276f5c, identical to spec/draft eab90671's (cleared in 478).
- **5179cf8d, 479 N1.** `session_tail` is read after the stop, and its source is named in every detail:
  - **On the emulator:** the received status packets are matched to net.log's sends by their first 16 bytes. If none was sent to the host port after the last one received, the tail skips are set apart as information ("counted and not marked", B11.7). Otherwise it is a part naming how many were sent unread.
  - **The model's own list** stands, as complete.
  - **Neither complete:** the list ends at the bench's last read, and a later skip is a part with `no_pass`.
  - `pause_marks`, before its session's stop, makes a tail skip a part.
  - T-B11-18's planned-pause windows count a skip with no status after it in `rx_lost` either way, with the count named.
  - T-B10-56 follows through `marked_loss`.
- So a skip is excused from the mark only where the radio's own record shows no status packet of that session after it. That is B11.7's exception and no wider.

## Clean-room
Judging code and the spec import. No stock behaviour.
