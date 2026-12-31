# HIS gate review 611: re/emu 22a6b71e..e6ea5a3c (605 N1's sentence, hw.pcgap's end at a read, T-EMU-96's polled round)

Verdict: **CLEARED**, no findings, one note (N1).
- This closes 605 N1's emulator part, and my correction of 31 Dec: T-EMU-96 now fails on the per-instance models.
- These are local commits, read-only here from emu's emu/timfix branch (the shared repository, which matches timfix-pg.bundle's c1d24074).
- The push may follow the whole smoke at e6ea5a3c with no further gate step, if the pushed head is e6ea5a3c.

## Range
- Three commits on 22a6b71e, no merges.
  - **b0f35db7:** CLOCKS-model.md, 605 N1's sentence. The request names two commits; this one is also in the range.
  - **c1d24074:** hw.pcgap's end at a read, T-EMU-95's waits and FIXTURES.md.
  - **e6ea5a3c:** T-EMU-96's polled round and a CLOCKS-model.md sentence.
- Files: CLOCKS-model.md, FIXTURES.md, net_test.c, G7250BenchAgent.cs, runner-selfcheck.json, testbench/__main__.py. +81, -22.
- Everything stays inside re/emu.
- Saved in .work/clean-room/r611/.

## Scans
- **Token hits:** TIM2, TIM6 and TIM7 in our own test scaffolding and its docs.
- stock and similar words: 0.
- No asserts removed. T-EMU-95's 120 s waits become 240 s; that is host time, not a verdict bound.

## Content
- **b0f35db7, 605 N1:**
  - After a WFI wake, reads lag true time until the next sync.
  - The lag is in the short direction only.
  - It is at most min(the wait, the instructions from the wake to the first read divided by MIPS).
  - This is the sentence I asked for. It closes 605 N1's emulator part, with fw's part in 607 and the bench's in 608.
- **c1d24074, hw.pcgap's end at a read.** Once NowUs is past until_us, a read ends the measure: armed is cleared, ended is set, and the hook is removed outside the lock. Before, only a hit after until_us ended it, so a window with no later hit said "running" for ever (hds27a at load 88).
  - Hits up to until_us count. A hit already in flight with t ≤ until_us still counts (pgReadEnded); no hit after until_us counts.
  - The time from the last hit to until_us is not a gap. That is the same as before, where a hit past the end ended the measure without counting its gap. So, as emu says, the verdicts are neither stricter nor looser.
  - Clear, arm and power-on reset pgReadEnded.
- **e6ea5a3c, T-EMU-96's polled round.** After the interrupt rounds, net_test runs n rounds of:
  - a busy wait of 137 x 64 TIM2 ticks (137 us at the 64 MHz timer clock) polling TIM2 alone;
  - then, with interrupts off, a TIM6-then-TIM2 pair, the same order as in the handler.
  - The offset is checked against the same first read; TIM6 reads at or above 0xF000 are left out.
  - The new check requires at least 30 pairs within ±32 ticks. At n = 40 about 37 pairs are used.
  - The reply grows to 62 bytes; the runner sign-converts words 12 and 13.
- **The A/B run, as reported, meets my rule of 31 Dec** (a new self-check clears only once a run shows it failing on the old model):
  - on 22a6b71e's models: passes 2 of 2, -2 to 0 ticks;
  - on e0851993's per-instance models: fails 2 of 2, up to 5328 ticks, where the side-by-side check passes.
  - CLOCKS-model.md records it (1600 to 5328 against at most 2).
  - So T-EMU-96 now guards the shared sync point on its own, not only through tim6_test.
- **hds28b (22a6b71e's whole smoke):** it failed only on host-time rows at loads 62 to 78, and every timer row passed. That is a load matter, not a model one. Those rows rerun in hds29, and the push waits for the whole smoke at e6ea5a3c.

## Note
- **N1: a hit in flight at the ending read.** The read marks the end under the lock and removes the hook afterwards. A hit callback that took its time t ≤ until_us before the read, but takes the lock after it, is still counted (pgReadEnded). So the record can grow by that one hit after the read that first says "ended". T-EMU-95's until() takes the first "ended" record.
  - The missed hit's gap is at most the one from the last counted hit to until_us, which is not counted anyway, so no verdict moves. The difference is one hit in the count.
  - Please do either of these, in the next commit that touches it:
    - read once more after "ended" and take that record; or
    - say in FIXTURES.md that the record is final at the second read after the end.
  - Also, at the next keyed gap row (T-A3-82 (f)), state that a stall running past until_us is not a measured gap, so tb sets until_us past the region it judges. This is an old property, now written down in FIXTURES.md.
- **Evidence:** keep the A/B diagnostics' run folders (both models, the Fu replies) in emu's .private with the run, as the counted evidence rule asks. They are the basis for this clearance.

## Clean-room
- Emulator-side only.
- Generic timer behaviour in our own test image; no G7250 value beyond the 64 MHz timer clock already used by the model.
- No stock behaviour, sequence or value. Nothing goes to the product side.
