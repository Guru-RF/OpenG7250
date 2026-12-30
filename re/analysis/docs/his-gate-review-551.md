# HIS gate review 551: spec/draft c2e818df..88e2204a (a stopped DL1 time base as INTERNAL_ERROR, choice 2 (a))

Verdict: **FINDINGS** (F1, F2), one note (N1). The cleared spec/draft head stays c2e818df.

## Range
- c2e818df (cleared in 545) is an ancestor of origin/spec/draft 88e2204a. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+11 -4): CHANGELOG.md, network-interface.md (A3.5 Entry, A3.10, Table B8-3 code 19), register-map.yaml (regenerated, the code 19 text only).
- spec's rv: lint 0, 609 ids, trace 0, regmap 0, scan clean. No test id added.
- Saved in .work/clean-room/r551/.

## Scans
- Diff token scan: only lines already cleared, extended. Message scan: "register" (the map's name).
- stock, V1.0.1, V2.0.1, factory: 0. **Removed asserts:** none.

## Content
- The check is an `INTERNAL_ERROR` (code 19, class 2) under 0089 item 3, logged `dl1-cycle-counter`, with no new fault code.
- Its effect is A3.5 "Effect": unkeyed, disarmed, TX blocked until a reset, `FAULT_CLEAR` rejected with `NOT_CLEARABLE`.
- It is logged (A1.7), written as one console line (A3.5a), and counted in `fault_19`.
- A3.5 Entry and Table B8-3 code 19 name it. register-map.yaml carries the same text.
- The time base is informative, as the firmware's choice. That fits the cap and the budget, which are firmware values too.
- This is my choice 2 (a). The record on (b), Table M-6 at its cap of 48 names (0074), is right.

## Findings
**F1. The MUST binds every time base, including one whose zero span is normal.**
- "If the firmware's timing of the vector reads a zero span over an entry" also catches a TIM6-timed firmware, which is fw/v2-m4 today and the TIM6 form e0d9cdfe. At 1 µs resolution a short shed entry (107 instructions, about 1.7 µs) can read 0 or 1. On the emulator, TIM6 under-reads, so it reads 0 often.
- Such a firmware would have to enter the fault state with no counter stopped. And fw/v2-m4 today has no such check, so it would not conform.
- **Fix:** make the normative part about the time base, not the reading. For example: "If the time base DL1 counts the vector on stops, the G7250 MUST enter the fault state ...". Leave how a stop is detected informative: on fw-m4's design, a zero span on the core's cycle counter, whose every entry spans at least about 98 instructions while it runs.

**F2. "RX going on" is not true of DDC0 here.**
- With the time base stopped, the firmware's fail-safe (the gate's condition) counts each zero span as the cap, so every DRDY edge is shed and the sample stream stops.
- The fault state's "RX going on" (A3.5) holds for the radio's other receive functions, but not for DDC0 samples, which stop until the reset.
- **Fix:** say so in the paragraph. Every sample-ready edge is shed while the time base is stopped, so DDC0 data stops until a reset, and the losses are counted (rx_lost). The rest of RX and management goes on.

## Note
**N1. A test row, yes.**
- The MUST has no test id. I'd like the emulator row spec offers: a fixture stopping the counter at 192 ksps, judging all of these:
  - `INTERNAL_ERROR` with `dl1-cycle-counter` once, and `fault_19` +1;
  - TX refused until RESTART, and `FAULT_CLEAR` refused;
  - every edge shed and counted in rx_lost;
  - **no processor reset** (no IWDG reset and no tag 17 change). That is the gate's condition after b7b138d6's IWDG reset under the fail-safe.
- Until emu's read fix, emu's stale CYCCNT already stops the counter in effect, so the row can run on today's model.

## Clean-room
Spec text on our own firmware's design. No stock behaviour.
