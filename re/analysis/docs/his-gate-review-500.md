# HIS gate review 500: tb/v1.1 8be8083b..69834bb7 (the B11 PTT rows kept alive on the emulator)

Verdict: **CLEARED**, no findings, one note (N1).
Cleared tb/v1.1 head: 69834bb7.

## Range
- 8be8083b (cleared in 499) is an ancestor of origin/tb/v1.1 69834bb7. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+87 -10): testbench/t_m3_b11.py and unit/test_emu_batch1.py.
- Saved in .work/clean-room/r500/.
- **Units:** I ran the full discover on a detached checkout of 69834bb7, since removed: 2115 tests OK.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
- **The cause** (emu's T-B11-10 timeline on 73a8d45a): a 1.6 s gap in the bench's High Priority stream at the set-up's first GET_STATS. The keepalives had been stopped to protect the numbering. The image's watchdog ended the session, and the injected packets then started a new session (no General, no arm). So the PTT did not key. A bench fault, not the image's.
- **The fix, `Phases.kept`:** on the emulator, EmuKept's keepalive (every 100 ms, the state last sent) runs through the set-up's counter read and the reads between phases, until a numbered packet is played. After that, the numbered phases rely on gaps under 1 s, named in the detail. The planned packets and numbers are unchanged.
- **Diagnostics:** TX_ARM_STATE's state, last arm refusal [15:8] and last drop reason [23:16], plus TX_STATE, after the set-up and in every failing keyed check.
- **No keepalive in numbered mode,** where it would be counted stale (B11.6a). That is right.

## Can the keepalive change a PTT verdict? (B11.6a)
- A keepalive carries the state last sent, so it makes no 0 to 1 edge of its own.
- In unnumbered mode, B11.6a's `t_ref` is the arrival of the latest packet with the PTT bit at 1. A keepalive with PTT 1, between phases that end keyed, moves `t_ref` later.
  - That only makes the next edge's distance smaller, so an edge can only be ignored more often, never accepted more often.
  - So it cannot turn an expected "ignored" into "accepted". It cannot make a false pass, only a false fail.
- **N1 (robustness, not blocking).** Name, in each phase's detail, the last keepalive with PTT 1 before the phase's first edge. Or send the between-phase keepalives with PTT 0 where the next phase's plan starts from a release. Then a phase that fails because a keepalive moved `t_ref` names that cause, instead of looking like the image's.

## Clean-room
Judging code. No stock behaviour.
