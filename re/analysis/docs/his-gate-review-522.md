# HIS gate review 522: tb/v1.1 0cc74f64..3954a933 (group B's bench fails)

Verdict: **CLEARED**, no findings.
Cleared tb/v1.1 head: 3954a933.

## Range
- 0cc74f64 (cleared in 519) is an ancestor of origin/tb/v1.1 3954a933. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+70 -7): testbench/t_m3_caps.py.
- Saved in .work/clean-room/r522/.
- **Units:** I ran the full discover on a detached checkout of 3954a933, since removed: 2136 tests OK.

## Scans
- Diff token scan: no hits. Message scan: "adc".
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
- **T-A3-02 on the emulator** judges each case only in its own hw.trace, from the case's start. Every `fresh()` power cycle restarts `t_us`, so `adc_at` had matched an earlier case's entry, giving the shared "applied at" and several Nones. A real bench fault, fixed.
  - The maximum TX time takes the key of A3.1a after the case's edge (the 165 ms had been an earlier case's key), and RF off by `rf_off_of` (not key 0, about 1030 ms).
  - The `LIMIT_TX_TIME` answer is checked. A refusal is a part with `no_pass` naming WRITE_STATUS, since then the limit in force is not the case's.
  - forward-held-over-L uses `rf_off_of`.
  - Before each case, where TX_STATE WARN is set, the PA temperature is reset and the filter waited out.
  - `reached_info` per row is information.
  - No `first_after` from 0 is left.
- **T-A3-11's break-in element** (held 0.4 s): a drive word living shorter than 10 ms inside it is an unkey and **fails**, naming TX_STATE's reason, limit id and FAULT_CODE. It is a part with `no_pass` only where the element itself was held under 10 ms.
  - That makes the CW fault of 28 Dec (FAULT code 10, 0.8 ms after the RF step) a fail, not a skip. It is the first half of item 7 of the keying list.

## Clean-room
Judging code. No stock behaviour.
