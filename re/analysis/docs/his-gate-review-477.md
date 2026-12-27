# HIS gate review 477: tb/v1.1 8d10c5ca..22c6f122 (with 475)

Verdict: **CLEARED**, no findings. 475 F1 is closed. The range f8354737..22c6f122 (475 and 477) clears whole.
Cleared tb/v1.1 head: 22c6f122.

## Range
- 8d10c5ca is an ancestor of origin/tb/v1.1 22c6f122. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- 11 files changed (+295 -28).
- Saved in .work/clean-room/r477/.
- **Units:** I ran the full discover on a detached checkout of 22c6f122, since removed: 2048 tests OK.

## Scans
- Diff token scan: no hits. Message scan: "MHz".
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: one ("round 1" in the notes), replaced by stricter ones:
  - round 2, the borrow's span and round 1's figures in the detail;
  - a short round without a borrow fails;
  - with no sock.log, a short round fails.

## 475 F1, closed (T-A1-26)
- A short round is repeated only where sock.log shows a borrow of the management socket (an OPEN on port 68 to the same socket's next OPEN on 7251; A1.11, 0041) overlapping it. The borrow is named in the detail with round 1's figures.
- Otherwise, and where there is no sock.log (the model), the first round is judged, and a short round fails.
- sock.log is started before and read after every round.
- So a reply loss with no borrow on record can no longer pass.

## The other items
- **T-B11-13, per fw-m4 on 08e38ede.** Where rf.log shows the 20 ms key reached RF before the 25 ms release, "nothing starts" from that release to the 60 ms edge stands.
  - Where it did not (its settle came first), the 25 ms release unkeys with no RF-gone wait. The 42 ms edge, accepted by B11.6a, keys at once (A3.1a), and the 45 ms release gives it up before RF.
  - The check then requires a start, and every start from 25 to 60 ms inside the 42 ms press (42 to 45 ms), and no RF on from 25 to 60 ms.
  - Still strict: an extra start or any RF fails. It is consistent with item 3, since with no RF before the edge there is no RF-gone wait to keep.
- **T-B10-32 also on the emulator.** The model's cases, plus `stream_stop_underrun` with duc.feed as information, naming the FIFO drain as the emulator's model. The zero-samples claim stays a part. Right, since the drain is the emulator's model, not the image's.
- **T-B10-51:**
  - The row's limit is 30 + 2 N s with repeats.
  - The case set-up resets the band (`cw_relays_at_f_tx`, `owner_relays_at_rx`), so each case's relays must move. The premise parts stay if the image does not move them.
  - This makes the planned repeats of 467 likelier to be planned, without loosening anything.

## 475 and 477 whole
T-B9-01 under (b1) with 474 N1's window (475); the reference model's 2 ms beside a stream (475); T-A1-26's rounds judged with the borrow checked (477); and the items above.

## Clean-room
Judging code. No stock behaviour.
