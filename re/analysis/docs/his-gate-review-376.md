# HIS gate review 376: tb/v1.1 8352d389..501de915

Verdict: **CLEARED**, no findings.
Cleared tb/v1.1 head: 501de915.

## Range
- 8352d389 is an ancestor of origin/tb/v1.1 501de915. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+156 -15):
  - testbench/t_radio_bodies.py;
  - unit/test_b6_09_bench_pause.py (new, 5 tests);
  - unit/test_b6_09_settle.py and test_radio_bodies.py, whose fakes follow the new call signatures.
- Saved in .work/clean-room/r376/.
- Units: I ran the full discover on a detached checkout of 501de915, since removed: 1931 tests OK, as tb reports.
- openg7250 reports the model: T-B6-09 passes in U, L and S.

## Scans
- Diff token scan: no hits beyond tb's own words. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
- **Run 1: one CAP_REQUEST.**
  - T-B6-09 read the capability record twice in a row from the same non-owner source (offered_rates, then need_record for ddc0_keyed_max). B4.4 item 4's once-a-second limit then made the second read depend on its retry.
  - Now the record is read once and handed on. cap_request's bounds are unchanged (B8.4's 5 ms, the 0.5 s wait, one retry after 1 s).
  - This is a bench fix with no judging change.
- **Run 2: the bench's keepalive pause.**
  - KeepaliveStamps notes each keepalive's host and radio time.
  - A short span with no sequence gap and no sign the radio kept streaming now becomes the bench's part, with no_pass set, but only when the bench left a gap of 1.0 s or more of radio time between two keepalives that began before the last DDC0 packet. Otherwise it is the fail as before. The same applies to the span at 192.
  - **The threshold is B5.6's own.** In RUN, the radio MUST go to standby after 1 s with no C&C packet from the owner. The bench's keepalive is a High Priority packet, a C&C packet. DUC I&Q is not C&C, so a running iq_feed does not keep the watchdog fed. A stop after such a gap is therefore what the spec requires of the radio, and attributing it to the bench is right.
  - **No pass can come of it.** The rule applies only to a short span with no gap and no sign, and it gives a part with no_pass, never a pass. A gap in the sequence, or a sign the radio kept streaming, is judged as before. A real radio stall with no bench gap stays a fail.
- **Clean-room.** Judging code on our own fixtures. No stock behaviour, no hardware fact.
