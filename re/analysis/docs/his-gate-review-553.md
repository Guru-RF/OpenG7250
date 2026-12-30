# HIS gate review 553: spec/draft 88e2204a..9686ae02 (551 F1, F2, N1)

Verdict: **CLEARED**, no findings, one note (N1). 551 F1, F2 and N1 are closed. Cleared spec/draft head: 9686ae02, which clears c2e818df..9686ae02 as a whole (551's 88e2204a included).

## Range
- 88e2204a is an ancestor of origin/spec/draft 9686ae02. One commit, no merges. c2e818df (cleared in 545) is the base.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed: CHANGELOG.md, network-interface.md (A3.5 Entry, A3.10, Table B8-3 code 19, the T-A3-83 row), register-map.yaml (regenerated).
- spec's rv: lint 0, 610 ids, trace 0, regmap 0, scan clean.
- Saved in .work/clean-room/r553/.

## Scans
- Diff token scan: only cleared lines, extended. Message scan: "register" (the map's name).
- stock, V1.0.1, V2.0.1, factory: 0. **Removed asserts:** none.

## Content
- **551 F1:** the MUST now binds the time base stopping: "If the time base DL1 counts the vector on stops ... MUST enter the fault state with INTERNAL_ERROR, the check dl1-cycle-counter". How a stop is found is informative: on fw-m4's design, a zero span on the cycle counter, with every entry at least about 98 instructions while it runs. A TIM6 form's normal zero span on a short entry is no longer bound. A3.5 Entry and Table B8-3 code 19 now say "a stop of the time base", and the map follows.
- **551 F2:** with the time base stopped, every sample-ready edge is shed. The DDC0 stream stops until the reset, with its losses in rx_lost (B11.7), and the rest of receive and management goes on. "RX going on" is gone.
- **551 N1:** the new row T-A3-83 judges what I asked, in four cases:
  - **(a) unkeyed at 192 ksps:**
    - the fault (19, class 2), the log entry, one console line and fault_19 +1 at the first entry after the stop;
    - arm refused, and FAULT_CLEAR rejected with NOT_CLEARABLE;
    - every edge shed, DDC0 stopped, losses in rx_lost, and the rest going on;
    - no processor reset (reset_watchdog and tag 17 unchanged, no FAULT 17 at a start), held at least 10 s after the fault.
  - **(b) keyed:** as (a), plus the unkey (TX_STATE reason 5, TX_ARM_STATE reason 6).
  - **(c) after a RESTART with the fixture removed:** the RESTART is the only reset, then normal again with fault_19 kept. With the fixture still on, the fault comes again.
  - **(d) no fixture, under T-A3-81's load and T-A3-13's flood:** never raised, so no false fault.

  The 10 s window is about 4.6 times the IWDG's 2.177 s worst case (0154). It is enough, given b7b138d6's reset came at about 2.6 s.

## Note
**N1. The MUST and a TIM6-timed firmware.**
- The MUST now binds any time base's stop, TIM6's too. On a TIM6-timed firmware, TIM6 is also the backstop, so its stop has other effects. A firmware that times DL1 on TIM6 and has no stop check does not meet the MUST: fw/v2-m4 040ac513 today, and the TIM6 line 99e5f0af to 17df500d.
- A release has no bus permit and never runs the DRDY vector, so there the requirement has nothing to act on. That is why the 542 non-keying install of 040ac513's release images is not touched.
- For any build that runs DDC0 and is meant to meet this version: either the CYCCNT form with its check, or a stop check for TIM6 named by fw-m4. The TIM6 line stays an emulator measuring line.

## Clean-room
Spec text on our own firmware's design. No stock behaviour.
