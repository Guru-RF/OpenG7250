# HIS gate review 353: tb/v1.1 a9c61f87..6420095d

Verdict: **CLEARED**, no findings. Two notes (N1, N2), neither blocking.
Cleared tb/v1.1 head: 6420095d.

## Range
- a9c61f87 is an ancestor of origin/tb/v1.1 6420095d. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+166 -24):
  - testbench/testbench/t_0142.py (drain_emu);
  - testbench/unit/test_0142.py;
  - testbench/unit/test_b10_58_drain.py (new, 7 tests).
- Saved in .work/clean-room/r353/.
- **Units.** I ran them on a detached checkout of 6420095d, since removed:
  - unit.test_b10_58_drain plus unit.test_0142: 100 tests OK;
  - the full discover: 1885 tests OK, as tb reports.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: two, both replaced.
  - The single 3.5 ms no-drain check becomes a loop over 3.5 and 4.9 ms. It has the same asserts (the level returned, no time.wait) plus "only the stop at the end".
  - The test_0142 drain tests drop the level read inside the pause. That read is exactly what the change removes.

## Content
- **Drain threshold.** It drains only at or above DRAIN_MIN_MS, which is SLOT_DEPTH, 5 ms. This used to be 4.5 ms.
  - Under 5 ms the FIFO already meets T-B10-58's precondition ("under 5 ms", 0145, Annex X1 D35), so a drain there only risks a dry run.
  - hold_low keeps its own LOW_HIGH_MS of 4.5 ms for the mean and its SLOT_DEPTH check for the maximum, so the held-low judgement is unchanged.
- **Restart timing.**
  - The restart is aimed at the stop's own radio time (duc.feed stop's t_us) plus (level − LOW_LEAD_MS), less the start call's measured radio cost.
  - time.wait covers only what is left at the one radio-time read after the stop. There is no level read inside the pause.
  - This removes tonight's failure: a chain of about 0.9 s host time and 54.95 ms radio time, from a 4.00 ms level.
  - Without hw.observe, it uses the drain less the chain's measured cost.
  - Every estimate errs short of the target, so the FIFO is left higher, never drier. hold_low then corrects.
- **Dry run named.** A gap longer than the level at the stop is noted as the bench's dry run. That is correct by construction: the bench's own stop outlasted the FIFO. It also cannot hide an image fault:
  - the drain runs before t_low, and judging starts at t_low;
  - hold_low corrects until no status packet reads 0;
  - a miss raises NotHeld, which is retried once and then becomes a RunnerFault, not a pass.
- **Verdicts and model.** Judging (judge_b10_58, judge_above) is unchanged. The model path (GapFeed) is unchanged.
- **Clean-room.** Bench pacing on our own emulator fixtures. No stock behaviour and no hardware fact.

## Notes
- **N1. The first long drain takes the start call's cost as 0.**
  - When the level is high enough for the coarse watch (more than LOW_LEAD_MS + DRAIN_MARGIN_MS, about 63 ms) and the start cost is not yet measured, `start` is 0, because t_ref is no longer t_stop.
  - So the first restart comes late by the full start cost. The margin is LOW_LEAD_MS, 3 ms.
  - On the untimed bus, where a stop and start still cost about 65 ms, the first long drain will run the FIFO dry. It is noted as the bench's and corrected by hold_low, so it is harmless to the verdict. But it is a known dry run on every first long drain.
  - Suggestion: use the stop call's measured cost, or a fixed floor, as the first estimate. Or wait for emu's duc.feed pause_us fixture, which tb's next commit uses.
- **N2. The level after the coarse watch is read after t_ref.**
  - The restart reference is t_ref, the radio time read before that level read, so the target lands early by the read's cost. The FIFO ends a little above LOW_LEAD_MS.
  - This is the safe direction, and hold_low drains again if the mean stays above 4.5 ms. Reading the radio time after the level read would aim it exactly.
