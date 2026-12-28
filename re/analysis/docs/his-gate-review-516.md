# HIS gate review 516: tb/v1.1 63cfd7a7..3f6a71e2

Verdict: **CLEARED**, no findings.
Cleared tb/v1.1 head: 3f6a71e2.

## Range
- 63cfd7a7 (cleared in 515) is an ancestor of origin/tb/v1.1 3f6a71e2. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+3 -1): testbench/t_m3_b11.py.
- Saved in .work/clean-room/r516/.
- **Units:** I ran the full discover on a detached checkout of 3f6a71e2, since removed: 2133 tests OK.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
- tb's model run at 63cfd7a7 found T-B11-02 failing, and the fault was tb's own, from 69834bb7 (500).
  - `arm_info` read TX_ARM_STATE and TX_STATE after the phases had stopped their keepalives.
  - With T-B11-02's truncated packets (not acted on, so no watchdog feed), its two register reads of 0.3 s each let the model's 1 s watchdog end the session before the whole packet.
- The set-up's arm reading now comes while the session still runs (each Host.write sends a keepalive first). It is one line moved.
- It changes no judgement: `arm_info` is diagnostics (500). It only stops the bench from ending its own session, a bench fault.

## Clean-room
Judging code. No stock behaviour.
