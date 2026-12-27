# HIS gate review 398: fw/v2-m4 cd323efe..76da49d8

Verdict: **CLEARED**, no findings. Tests only. 394 N1 is closed.
Cleared fw/v2-m4 head: 76da49d8.

## Range
- cd323efe (cleared in 394) is an ancestor of origin/fw/v2-m4 76da49d8. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed: crates/radio/tests/keyed_timeout_b10_5.rs (+10 -5).
- Saved in .work/clean-room/r398/.
- **Full line** (rgate-test-76da49d8.log):
  - 325 "test result: ok", none with failures;
  - twelve ==RUN== and twelve CLIPPY-OK;
  - FULL-LINE-OK at the chain's end;
  - no FAILED;
  - ==COMMIT== 76da49d8;
  - "rgate: ended DONE code 0".
- Flash is unchanged: A 225580, B 225612.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none. The `let _ = refused_before;` placeholder goes, and the assert comes back.

## Content
- **394 N1. Closed.**
  - The test board gets `no_key_settle`, so Keyer::key_settles answers false. The tick-at-RF-gone trials run with the relays' settle before the key, as before 13777f6f.
  - There the tick rule decides. With it, every phase keys within the bound, which the test asserts. Without it, `refused_before > 0` is asserted again.
  - So a change that undid 07d02618's tick at RF gone would fail this test once more.
- **Production code is untouched.** Builds without the key's own settle step take exactly this path. So the test also covers the branch 13777f6f leaves for them.
- **Clean-room.** Tests on our own firmware. No hardware fact, no stock behaviour.
- **Next.** 988fc4f1 follows: the fault path back to 18.8 µs, with SAFE_STATE's head PB14, PC7, PF4, PF6, PH11, then PA10 and PH10, and RESET_PLAN B, C, F, H, A. When it comes, I will check two things:
  - every T/R port is still before port A, so A3.6 after Table A3-6b holds;
  - check-safe-margin's lines in the next set's build log.
