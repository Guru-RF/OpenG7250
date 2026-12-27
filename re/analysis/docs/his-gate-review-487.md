# HIS gate review 487: tb/v1.1 720b3877..18328506

Verdict: **CLEARED**, no findings.
Cleared tb/v1.1 head: 18328506.

## Range
- 720b3877 (cleared in 482) is an ancestor of origin/tb/v1.1 18328506. Two commits (18625939, 18328506), no merges.
- Author and committer are on8st <258096273+on8st@users.noreply.github.com> on both.
- Eight files changed (+204 -36).
- Saved in .work/clean-room/r487/.
- **Units:** I ran the full discover on a detached checkout of 18328506, since removed: 2086 tests OK. 18625939's message says 2088, a slip in the message only; the count there is 2084, as tb noted.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content, against the rows
- **18625939: group B's first part also on the emulator** (T-A3-31, T-B8-13, T-B8-14, T-A3-19, T-A3-44).
  - The sensors are raw words through tb's simulated set. `temp_settle` holds each PA temperature step (P-SEN-4's filter, 5 s) until the awaited state, or 5 time constants of radio time.
  - **T-A3-31** ("PA temperature at or above T4", drop reason 6 `FAULT`, `PA_OVERTEMP`) runs at T4 + 10 °C. Inside "at or above T4", and clear of P-SEN-2's plausibility edge, which HOT_MC would hit.
  - **T-B8-13** ("at or above T3") is the filtered value crossing T3 under a raw value 5 °C above it, below T4. That is the row's own meaning for a filtered sensor (A3.4a).
  - Every row names the emulator's limits. The radio side is unchanged.
- **18328506: T-B10-07** ("no High Priority packet for 500 ms ... unkeys and keeps the arm") counts the unkey from the last High Priority packet's arrival in net.log (the radio's clock) where offered, else hw.observe.
  - That is the arrival basis B10.5 uses (c2232be0), as T-A3-81 (a) does.
  - The bound is unchanged. The model's S runs, which had failed 1 in 3 at 202.14 to 202.83 ms because hw.observe was read after the send, now pass 5 of 5 at 200.07 to 200.86 ms.
  - A measurement fix, not a looser bound.

## Clean-room
Judging code. No stock behaviour.
