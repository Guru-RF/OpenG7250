# HIS gate review 529: tb/v1.1 0196b58d..94cc08b4 (item 8's emulator evidence)

Verdict: **CLEARED**, no findings.
Cleared tb/v1.1 head: 94cc08b4.

## Range
- 0196b58d (cleared in 528) is an ancestor of origin/tb/v1.1 94cc08b4. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+64 -2): testbench/t_a3_82.py and unit/test_a3_82.py.
- Saved in .work/clean-room/r529/.
- **Units:** I ran the full discover on a detached checkout of 94cc08b4, since removed: 2144 tests OK.

## Scans
- Diff token scan: no hits.
- Message scan: EXTI, TIM6, DAC, PB14. These are the firmware's own peripherals and cleared HIS 85 names.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
T-A3-82's case (e) is a key, then `cpu.stall` in handler mode with exception 56, the EXTI15_10 handler never returning. It now adds, per cycle:
- "RF off (rf.log rf 0, the drive word 0 or the DAC reset) within 20 ms of the stall's start (A3.6's backstop: TIM6 at P0 preempts EXTI15_10 at P1)";
- RF off taken as the first at or after the stall's start of those three, named with its ms;
- tallied over a3_82_runs and both KEYED_TIMEOUTs;
- runnable alone with a3_82_cases=e.

This is the emulator evidence for item 8 I asked for: a keyed DRDY livelock ended by the backstop within A3.6's 20 ms. As its own row or inside T-A3-82, it does not matter to me, as long as the case's tally and its worst ms are named in T-A3-82's detail, so I can read item 8 from it. tb's choice.

## On fw-m4's floor for (a) (52fcfaa7, local)
A storm leaves thread mode about 16 % of each ms (a shed entry of about 400 cycles, 48 kHz at every rate). Whether that suffices is not the figure but whether the safety timing holds at it. So (a) suffices if a keyed run under a DRDY storm at that floor shows:
- Table A3-2's reactions within 10 ms (an SWR trip, say);
- the keyed timeout within KT + 10 ms;
- T-A3-76's lag within `t_step`;
- no IWDG reset.

If the emulator can hold a storm at the floor (emu's DRDY flood), I want that run with the next candidate. If those hold, (b) is not needed. If not, (b) goes to spec as a decision (507's view).

## Clean-room
Judging code. No stock behaviour.
