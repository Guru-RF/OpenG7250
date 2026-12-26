# HIS gate review 378: fw/v2-m4 09dc1edd..07d02618

Verdict: **CLEARED**, no findings. The threshold build checks out as openg7250 asked. This is the fix 0153 (c) rests on (review 377).
Cleared fw/v2-m4 head: 07d02618.

## Range
- 09dc1edd (cleared in 374) is an ancestor of origin/fw/v2-m4 07d02618. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- The local ids 95df1af4 and cbabebd4 were amended before the push. This is the commit on origin.
- Seven files changed (+153 -5):
  - board/app/src/main.rs, net.rs and p2.rs;
  - crates/radio/src/session.rs and crates/safety/src/keyseq.rs;
  - crates/radio/tests/keyed_timeout_b10_5.rs;
  - crates/layout/tests/forbidden.rs.
- Saved in .work/clean-room/r378/.
- **Full line** (rgate-test-07d02618.log):
  - 325 "test result: ok", none with failures;
  - FULL-LINE-OK 2;
  - eleven ==RUN== and eleven CLIPPY-OK;
  - no FAILED;
  - ==COMMIT== 07d02618;
  - "rgate: ended DONE code 0".
- **Flash:** A 224556, B 224556. That is 256 under 09dc1edd.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: two layout pins, each replaced by a stricter one following the new text: the unkey poll in µs, and safety_tick_due's body naming the new rule.

## Content
- **UnkeyRun::gone_due_us** gives t0 + `t_rf_off` for a pending unkey, and None otherwise. The keyseq test checks it to the µs: "not before" at −1 µs, Ended at the due time, None once ended.
- **session::safety_tick_due(now, last, gone_due)** is due once 2 ms old, as before, and also at the RF-gone time when no tick has run since it came. The host test (7 asserts) covers both, and checks that a due time already behind the last tick changes nothing.
  - p2's safety_tick_due calls it.
  - net.rs's idle sleep also wakes at a future gone_due.
  - It is the same tick and the same unkey sequence, only earlier. The tick's work and the 2 ms rule are unchanged.
- **main.rs's unkey poll** now uses µs (crate::now().as_micros()) in place of now_ms × 1000, matching the run's µs start.
  - In guard mode RF gone is `now_us >= t0 + t_rf_off`, so it is never before `t_rf_off`.
  - Before, flooring to the ms could only make it later.
- **The emulator's case as a host test.** A keyed retune, the unkey on the release, the edge 0.3 ms later, a check every 100 µs, over 5 ms fractions × 20 tick phases.
  - With the rule, a refusal panics. Without it, some edges are refused (asserted above 0).
  - The worst case is 49.7 ms, inside the 50 ms bound.
- **Safety.** It only brings an evaluation of RF gone forward to the moment it can first be true. Nothing is released before RF is gone: the guard's comparison and the reading's are unchanged. AtBound still comes at T_RESET_WAIT. The stall backstop is untouched.

## The threshold (prf3-mode0) build, as asked
- In threshold mode, `UnkeyRun::poll` judges RF gone as follows:
  - with a reading, only by `reading < p_rf_off_mw`;
  - with no reading, at t0 + `t_rf_off` (and not while RF off is failing).

  The extra tick at gone_due only runs that same poll once more, at `t_rf_off`.
- **With a reading, nothing changes:** a reading at or above `P_rf_off` keeps the wait, at any time.
- **With no reading,** the gone time was already `t_rf_off` and is now judged at it, not up to a tick later. That is the same rule as guard mode.
- The RF_NOT_KEYED report (AtBound) still comes at T_RESET_WAIT, never at `t_rf_off`, so the extra tick cannot bring a fault forward.
- relays.rs's RfGoneBy comment ("`t_rf_off_us` … bounds the wait of item 3 only, never judges RF gone") holds for the reading case.
- The host test is cfg(not(prf3-mode0)) because its rig has no readings. The threshold path is the unchanged poll above, and the rest of the full line covers it.

## For 0153
fw-m4's fix is now on origin and cleared as 07d02618. spec can replace the stale local id 95df1af4 (377 N1) with 07d02618, and ON8ST can close 0153 as (c) when they choose.

## Clean-room
Our own firmware's scheduling. No hardware fact, no stock behaviour.
