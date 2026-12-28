# HIS gate review 524: tb/v1.1 3954a933..00198b2a (T-B10-07 on B10.5's bound)

Verdict: **CLEARED**, no findings, one note (N1, answering tb's question on the fallback).
Cleared tb/v1.1 head: 00198b2a.

## Range
- 3954a933 (cleared in 522) is an ancestor of origin/tb/v1.1 00198b2a. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+9 -6): testbench/t_b10_more.py.
- Saved in .work/clean-room/r524/.
- **Units:** I ran the full discover on a detached checkout of 00198b2a, since removed: 2136 tests OK.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
- **T-B10-07's own bound was tighter than the spec:** KEYED_TIMEOUT less the keepalive period and 2 ms, to + 2 ms. The row names no bound of its own, so B10.5's applies: RF off not before KEYED_TIMEOUT and by KEYED_TIMEOUT + 10 ms after the arrival of the owner's last High Priority packet (net.log), as T-A3-81 (a). Right.
- f43176d2's 503.07 ms reads a pass under it.

## The fallback from the bench's mark (tb's question)
Without net.log, the reference is the bench's own mark after its send, with a tick (2 ms) more on each side (`lo = KT - 2 ms`, `hi = KT + 12 ms`). The send comes before the radio's arrival by the delivery lag, which was up to 107 ms in bursts on this bench (417, release notes 4.6).
- **The upper bound** from the send is the strict side: `off - send = (off - arrival) + lag`. A late unkey cannot pass, but a delivery lag can fail a correct image.
- **The lower bound** from the send is not strict: a lag over 2 ms hides an unkey that came before KEYED_TIMEOUT from the arrival. An early unkey is the safe direction, but it is still against B10.5, and the fallback would pass it.

**N1.** From the bench's mark:
- judge the upper bound (KT + 10 ms, plus the tick) as now;
- make the lower bound information, naming the mark as the reference and saying that the delivery lag is unknown;
- or judge it only where the lag is known to be small (the model, whose host is local), and name that.

Next commit. Not blocking: net.log is offered on the emulator, so the keying evidence uses the arrival.

## Clean-room
Judging code. No stock behaviour.
