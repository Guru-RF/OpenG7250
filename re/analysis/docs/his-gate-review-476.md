# HIS gate review 476: spec/draft 347b464f..e8b0eaed

Verdict: **CLEARED**, no findings.
Cleared spec/draft head: e8b0eaed.

## Range
- 347b464f is an ancestor of origin/spec/draft e8b0eaed. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+9 -2): spec/network-interface.md (B11.7, T-B6-09) and spec/CHANGELOG.md.
- Saved in .work/clean-room/r476/.
- openg7250 reports ff, lint 0 of 609, trace 0 and scan clean.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.

## Content
B11.7 now says the loss mark (byte 30 bit 0) is a field of the session's own High Priority status:
- it is set in that session's next status packet;
- a loss after the session's last status packet (its session ended first) is shown by the sequence skip and counted (`rx_lost`, `rx_late`), but not marked;
- the bit is not carried into a later session, which starts with it clear.

T-B6-09's marks rule excepts a skip after its session's last status packet.

- **A clarification, not a relaxation.** The old text asked for a mark in "the next status packet" without saying whose. Where the session ends before another status packet, no packet of that session can carry it, as in emu's case on 08e38ede's timed T-B10-55: a skip 7 ms before the bench's Stop, no status after it. The loss is still visible (the skip) and counted.
- **Not carrying the bit is right.** A later session may be another host's, and a mark there would report a loss in a stream it never had (B2.7's session rules).
- **Not safety-related.** These are RX-loss reports.

## Clean-room
Spec text. No stock behaviour.
