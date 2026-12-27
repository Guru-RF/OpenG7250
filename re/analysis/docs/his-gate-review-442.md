# HIS gate review 442: ctl/mit-m4 4bb0cd62..e164ca1f

Verdict: **CLEARED**, no findings.
Cleared ctl/mit-m4 head: e164ca1f.

## Range
- 4bb0cd62 (cleared in 356) is an ancestor of origin/ctl/mit-m4 e164ca1f. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Saved in .work/clean-room/r442/.
- ctl's check.sh: 865 passed, as reported. I did not rerun it.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: each one is replaced by the same assert at the new figure.

## Content
- **`rfpath::BOUND_US`** = 97 750 (98.75 ms less `t_step`, 0153 (a)).
  - `measure rfpath` derives `t_rf_off_us` = 97 750 − `t_settle_us`.
  - `measure check` holds a 0.7 file to that, and `measure prf3`'s check 4-d takes 97 750.
  - The "not above 0" stop moves to a `t_settle` of 97.75 ms or more. Its test is 88 864 × 1.1 = 97 751, rounded up.
- **The example.** 6 100 × 1.1 = 6 710, and 97 750 − 6 710 = 91 040 = 0x163A0, so P-RF-3 is 0100000000000163a0. That matches fw's ctl_encodings fixture (441).
- **`PA_OFF_AFTER_UNKEY > 97 750 µs`.** It is still longer than `t_rf_off`'s bound, which is now 97.75 ms. The assert follows the bound, and the constant is unchanged.
- **README, RUNBOOK and CHANGELOG** follow.
- **Safety.** Until fw's 0153 change is on a set, a ctl-derived pair under the new rule is 1 ms below the old one, so the old firmware accepts it. Once fw is at 97.75, a pair from an older ctl is refused (438). Both fail safe.
- **ctl** is the host tool g7250ctl, not the radio's controller (0023), so it is in scope.

## Clean-room
Our own host tool. No stock behaviour.
