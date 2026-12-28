# HIS gate review 513: tb/v1.1 045b43c3..ae853433 (with 511)

Verdict: **CLEARED**, no findings. 511 F1 is closed. The range 9ad45f2a..ae853433 (511 and 513) clears whole.
Cleared tb/v1.1 head: ae853433.

## Range
- 045b43c3 is an ancestor of origin/tb/v1.1 ae853433. No merges.
- Author and committer are on8st <258096273+on8st@users.noreply.github.com>.
- Four files changed (+128 -31).
- Saved in .work/clean-room/r513/.
- **Units:** I ran the full discover on a detached checkout of ae853433, since removed: 2131 tests OK.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## 511 F1, closed
T-A3-02's timed rows and T-A3-13's flood SWR case judge the time from the word applied:
- within the bound, a pass;
- between the bound and the bound plus the channel's read period (`read_period_us`, P-SEN-2 in the set in force), a part naming both figures, with `no_pass`;
- beyond that, a fail. An UNKEY 500 ms late fails.

Channels with no period in the set (supply, forward, reverse) have the bound alone, so anything over it fails. That is the strict side, and it means T-A3-13's SWR case under the flood fails beyond 10 ms.

So a late reaction can no longer hide as "not judged", and item 5 of the keying list reads T-A3-13 as before: a skip with every check ok, with no timing part beyond the read period.

## Also in this range
- An UnboundLocalError in T-A3-02's emulator body (f6e6319c) is fixed.
- **The SEND sweep** (A3.6, my view of 28 Dec):
  - T-A3-27 and -30 time RF off by `rf_off_of` (plus `t_rf_off` on a guard build), and T-A3-30's key is rf 1;
  - T-A3-46 and -49 are judged on the T/R lines, with their SEND half a part naming why (no pin for SEND in this build, P-SYS-8), with `no_pass`.

## Clean-room
Judging code. No stock behaviour.
