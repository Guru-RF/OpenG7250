# HIS gate review 374: fw/v2-m4 40b6f87d..09dc1edd

Verdict: **CLEARED**, no findings. One note (N1), which carries 358 N1 forward.
Cleared fw/v2-m4 head: 09dc1edd.

## Range
- 40b6f87d (cleared in 369) is an ancestor of origin/fw/v2-m4 09dc1edd. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- The earlier 1191d622 was amended before it was pushed. It is on no remote branch.
- Files changed (+50 -2):
  - board/app/src/net.rs (+11);
  - crates/layout/tests/forbidden.rs (the pin follows);
  - crates/radio/tests/read_bounds.rs (a new host model).
- Saved in .work/clean-room/r374/.
- **Full line** (rgate-test-09dc1edd.log):
  - 325 "test result: ok", none with failures;
  - FULL-LINE-OK 2;
  - eleven ==RUN== and eleven CLIPPY-OK;
  - no FAILED;
  - ==COMMIT== 09dc1edd;
  - "rgate: ended DONE code 0".
- **Flash:** A 224812 and B 224812.
  - That is +128 and +96 over 40b6f87d.
  - It is still 256 and 288 under ef9bbf45.
  - openg7250 accepts 371fe598's margin as covering it.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none. The T-A1-38 layout pin is replaced by one that matches both branches and keeps the order: unkey, pushes, then the reply.

## Content
- **The change.** Before a management reply with events waiting, B9.4's 1 ms push spacing (T-A1-38) is now waited out by calling read_hp until 1 ms has passed, but only while keyed beside a DUC stream. Unkeyed, the sleep stays.
  - The same pushes then go out by flush_before_reply, and then the reply, in the same order as before.
  - read_hp is the pass's own check: 1027, the safety tick when due, then 1029. So the busy wait gives the tick more chances to run, not fewer.
  - Anything read_hp handles during the wait is handled as in any pass. Events it raises go out by the same flush, under the same spacing rule.
- **The host model.**
  - At 192 kS/s with two datagrams held, one stretch between checks loses nothing up to 1.4 ms. It loses at some phases at 1.73 ms and at every phase at 2 ms.
  - A GET_STATS request with the spacing checked loses none. Slept, which comes to about 1.8 ms with the fault sync and the send, it loses at some phases.
- **Within 0152 (a)** (ON8ST, 26 Dec; review 348): the same results at lower cost, with the tick untouched.
- **Clean-room.** Our own firmware's scheduling. No hardware fact, no stock behaviour.

## Note
- **N1. The handling step itself is in the losing zone.**
  - The new model says a stretch of 1.73 ms between checks loses at some phases, and it names 1.73 ms as step_mghandle_us for the setup's SET_CALIBRATION. 358 N1 raised the same measured 1724 µs.
  - 4822f093 puts a check after the handling, not inside it. So a request whose handling alone runs about 1.7 ms can still drop a 1029 datagram.
  - The model's GET_STATS case uses 900 µs of handling, so it does not show this.
  - The emulator rerun's gap_1029, with the step maxima beside it, decides whether such a request comes while keyed in T-B10-54 and -55. If it does, the handling needs a split of its own, under 1.4 ms per stretch.
