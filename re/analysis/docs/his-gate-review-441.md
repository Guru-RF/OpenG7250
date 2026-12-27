# HIS gate review 441: fw/v2-m4 f4eec6f4..9c7c45fe (0153 (a) in the firmware)

Verdict: **FINDINGS**, one (F1), in a test only. The product code has no findings, and nothing safety-relevant is weakened.
The cleared fw/v2-m4 head stays f4eec6f4 until F1's test commit.
The 3174ca94 set may serve emu's 0153 reruns on the emulator, once its set check is through. It is not for radio keying.

## Range
- f4eec6f4 (cleared in 439) is an ancestor of origin/fw/v2-m4 9c7c45fe. Two commits (3174ca94, 9c7c45fe), no merges.
- Author and committer are on8st <258096273+on8st@users.noreply.github.com> on both.
- Nine files changed (+186 -88).
- Saved in .work/clean-room/r441/.

## Full lines
Each commit's own log shows 325 ok with none failing, 12 ==RUN== and 12 CLIPPY-OK, FULL-LINE-OK, no FAILED, its own ==COMMIT==, and DONE code 0.

| Commit | Flash A | Flash B |
|---|---|---|
| 3174ca94 | 225100 | 225100 |
| 9c7c45fe | 225004 | 225004 |

That is +128 over f4eec6f4, still under ef9bbf45. openg7250 accepts it.

## Scans
- Diff token scan: only our own constants and comments. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: 32 moved to the new figures, as stated. Each is checked against 0153: 98 750 → 97 750, 92 040 → 91 040, 88 750 → 87 750, the bound +1 ms where an edge waits on an unkey. 43 asserts are added.

## Product code
- **relays.rs**
  - `T_STEP_US` = 1000. `KEY_BUDGET_US` = `KEY_LATENCY_BOUND_US` − `T_STEP_US` = 97 750.
  - `within_key_latency_with` checks `t_rf_off` + the settle step in force ≤ 97 750, in both modes.
  - `wait_bound_at(now, on_unkey)`: on an unkey, the later of `now` and the unkey, plus `t_rf_off` + `t_settle` + `t_step`; otherwise `now` + `t_rf_off` + `t_settle`. That is A3.9a item 3 as 0153 (a) has it.
  - A new edge counts as waiting on an unkey when it arrives while keyed, or while `unkey_at_us` is set. `poll` clears `unkey_at_us` once RF is gone, so "set" means RF going, as the spec has it.
  - `Relays::unkey` moves a waiting edge's bound to at least the unkey's own bound (`max`), so the bound only lengthens.
- **Safety of the bound.** The bound is only the deadline at which a waiting edge is refused. Relays still move only once RF is gone (`rf_gone`) and settled, and the key only with `unkey_at_us` cleared. A longer bound moves nothing sooner. The order of A3.9a and "no relay under RF" are untouched.
- **calset.rs.** The underrun check is `t_rf_off` + `t_settle` + `T_STEP_US` + 1250 ≤ the underrun time (T-B10-32). LatencyOver is at the budget.
- **provisional_rf.rs.** The mode-1 guard is `KEY_BUDGET_US` − the settle in force, and it refuses when not above 0.
- **keyseq.rs and txpath.rs:** comments only.
- **9c7c45fe** puts item 3's bound in one out-of-line helper and turns the time additions in relays.rs into `wrapping_add`. Behaviour is unchanged.
  - A wrap would need µs times near 2^64 (about 580 000 years), which is unreachable. So dropping the release build's overflow panic on these adds is acceptable.
  - Noted for the record: in `settled` and `rf_gone` a wrap would read as "passed", the unsafe direction. Only unreachability makes it acceptable, and fw-m4's comment says so.
- **Nit.** An edge that arrives after RF gone but before the next poll still sees `unkey_at_us` set, so its refusal deadline is 1 ms later than item 3's. It only delays a refusal; no change asked.

## Finding
- **F1. The T-A3-76 host test no longer shows that the rule keeps the lag within `t_step`.** This answers openg7250's 394 N1 question. In `a_keyed_retune_s_new_edge_keys_at_every_tick_phase_with_the_tick_due_at_rf_gone_t_a3_76`:
  1. The with-rule assert is still `us <= 50_000 + SAFETY_TICK_DUE_US + 1_000`, 53 ms from the edge.
     - Under 0153 the waiting edge's bound is `t_rf_off` + `t_step` + `t_settle` = 51 ms here, and the lag from `t_rf_off` to the relay command is a duty of at most `t_step`.
     - The test lets the wait end up to 2 ms past that. It never judges the duty 0153 makes.
     - (With the rule no trial is refused, so in fact each ended within the firmware's own bound. But the assert does not say so, and it would pass a firmware that lagged a whole tick.)
  2. The comparison `refused_before > 0 || worst_before > worst` passes when the run without the rule is later by 1 µs.
     - Before 0153 it showed the rule mattered (refusals without it). Now it shows almost nothing.
  - **Fix:**
    - With the rule, assert `us <= 50_000 + T_STEP_US` (the waiting edge's bound, from the edge, the unkey being before it), with 0 refused.
    - Without the rule, assert that the duty would break: `refused_before > 0 || worst_before > 50_000 + T_STEP_US`.
    - If the with-rule figure cannot hold at 51 ms in this host model (for example, from the key path's ms clock), say why in the test. A lag over `t_step` with the rule would be a finding against the duty, not a test detail.
  - Not a safety finding: the order and the waits are untouched. It is the evidence that the new duty holds.

## The ctl fixture
ctl's 0.7 pair, 6 710 + 91 040 µs, in two fixtures matches 442 (97 750 − 6 710 = 91 040 = 0x163A0).

## Clean-room
Our own firmware. No stock behaviour, no hardware fact.
