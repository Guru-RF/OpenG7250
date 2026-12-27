# HIS gate review 496: tb/v1.1 fe1599d6..89ca549a

Verdict: **CLEARED**, no findings. openg7250's question on T-A3-34 is answered below: yes, it is right.
Cleared tb/v1.1 head: 89ca549a.

## Range
- fe1599d6 (cleared in 495) is an ancestor of origin/tb/v1.1 89ca549a. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Seven files changed (+196 -14).
- Saved in .work/clean-room/r496/.
- **Units:** I ran the full discover on a detached checkout of 89ca549a, since removed: 2110 tests OK.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
- **T-A1-40.** Each race is placed by two net.inject calls on the radio's clock: `UPDATE_BEGIN` 200 ms ahead, then the arm write aimed at its placed time, ±300 µs alternating.
  - Judged only over races whose placed times lie within 1 ms: never both, never neither, and both outcomes seen.
  - Other races are set apart as a part naming the times. a1_40_runs defaults to 40, and the rest of the 1000 is a part.
  - Honest about the races that do not meet the plan.
- **T-B11-06.** PTT with duc.feed at 384 ksps for 1 s of radio time:
  - still keyed;
  - no DUC0 underflow in the last 0.1 s;
  - the excess counted lost (gap_1029 + drop_1029 + duc_fifo_drop ≥ 30 % of the packets fed).
  - "Whole packets only inside the FIFO" is a part (the model's duc.fifo).
- **T-A3-26** stays the model's, since only duc.fifo shows its claims. The rules' time.scale is dropped from needs where no body uses it.

## T-A3-34 and LIMIT_TX_TIME 3000 ms
The row: CW break-in with element gaps shorter than the hang delay "for 5 min unkeys at the maximum continuous TX time; with gaps longer than the hang delay the timer restarts at every key" (A3.4d).
- `LIMIT_TX_TIME` (0x0230) is an owner-writable register: the built-in value is 300 000 ms, and a stricter write is accepted (Table A3-2, B8.6; T-A3-03).
- The body writes 3000 ms, expects the unkey 3000 to 3010 ms after the key with reason 4 and limit id 7 (`LIMIT_TX_TIME`), checks that the timer restarts with gaps longer than the hang delay, and writes 0 at the end (back to the persistent value).
- **So it is right on every build, the emulator's included.** It is a limit in force written through the protocol, not a build constant. The row's "5 min" names the built-in value, and "the maximum continuous TX time" is the one in force. The note says so.
- If a build ever refused the write, the unkey would not come at 3000 ms and the row would fail, never pass. A check of the write's answer would name that cause sooner. Optional, not asked.

## Clean-room
Judging code. No stock behaviour.
