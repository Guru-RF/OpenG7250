# HIS gate review 447: fw/v2-m4 9c7c45fe..ad40e16e (with 441)

Verdict: **CLEARED**, no findings. 441 F1 is closed. With 447, the range f4eec6f4..ad40e16e (441 and 447) clears whole.
Cleared fw/v2-m4 head: ad40e16e.

## Range
- 9c7c45fe is an ancestor of origin/fw/v2-m4 ad40e16e. One commit, tests only, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- The only file changed is crates/radio/tests/keyed_timeout_b10_5.rs (+12 -5).
- Saved in .work/clean-room/r447/.

## Full line
Its own log shows 325 ok with none failing, 12 ==RUN== and 12 CLIPPY-OK, FULL-LINE-OK, no FAILED, `==COMMIT== ad40e16e`, and DONE code 0.

Flash A and B are both 225004, unchanged from 9c7c45fe, as a tests-only commit should be.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: two, each replaced by a stricter one. One assert is added.

## 441 F1, closed
In the T-A3-76 host test:
- **With the rule:**
  - each phase must end within `BOUND_US` = 50 000 + `T_STEP_US` = 51 ms. That is item 3's bound for this edge, the later of edge and unkey being the edge, 0.3 ms after the unkey.
  - A refusal panics (`unwrap_or_else(... panic!)`), so 0 refused.
  - The worst trial must be ≤ `BOUND_US`.
  - The old 53 ms envelope (bound + a tick + 1 ms) is gone.
- **Without the rule:** `refused_before > 0 || worst_before > BOUND_US`, so the duty would break.
- **Figures on 9c7c45fe:** 49 700 µs at most with the rule, and 51 600 µs without it, 0 of 100 refused. The rule keeps every phase 1.3 ms inside the bound, and without it the wait passes the bound by 0.6 ms. So the test now shows the rule matters, as 394 N1 and 441 F1 asked.
- The ms clock of the key path does not stop the 51 ms bound holding. The with-rule worst is 49.7 ms.

## 441 and 447 whole
- **3174ca94:** 0153 (a) in the firmware, as reviewed in 441, product code without findings.
- **9c7c45fe:** the out-of-line helper and wrapping adds (the wrap unreachable; noted in 441).
- **ad40e16e:** the test that judges the `t_step` duty.

**For keying,** a set at 9c7c45fe or later, built and checked as in 429 and 445, can come for radio-keying clearance. It also needs the keying evidence on its own code (the j5 list, with tb's 446 F1 in).

## Clean-room
Our own firmware's test. No stock behaviour.
