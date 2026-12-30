# HIS gate review 603: fw/v2-m4 b96e5127..7cb933ef (the follow-up to 596 to 602's notes)

Verdict: **CLEARED**, no findings, one note.
- Closed: 596 N1, 598 N1, 600 N1, 601 N1, 602 N1 and 602 N2.
- 601 N2 stays an emu measure before a keying build.
- Cleared fw/v2-m4 head: 7cb933ef.

## Range
- b96e5127 is an ancestor of origin/fw/v2-m4 7cb933ef. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files (10, +286 -37): board/app/src/{backstop,net,p2,telemetry}.rs; board/check-flash-poll.py (new); build.sh; crates/layout/tests/forbidden.rs; crates/radio/src/telemetry.rs; crates/safety/src/{flash_wait,keypath}.rs.
- Saved in .work/clean-room/r603/.

## Scans
- **Token hits:** TIM6 (SR.UIF), IWDG1_KR with its key value 0xAAAA, "register".
  - TIM6 and the IWDG are cleared names on the product side.
  - The IWDG key value comes from the part's reference manual, a part fact, not a board or stock one.
- stock and similar words: 0.
- **Removed asserts (four):**
  - limits_step's and now_us's body pins, rewritten to the new bodies;
  - two gap tests: "no gap from before the arm" and "no gap across the unarmed stretch" become exact values counted from the arm edge (0 at the arm itself, 1000 from the re-arm). They are stricter.

## Full line (fw-m4's log rgate-test-7cb933ef, job mya9aapi)
- ==COMMIT== 7cb933ef7862.
- 325 ok, 0 FAILED, 12 CLIPPY-OK, FULL-LINE-OK twice, 13 ==RUN==. DONE code 0.
- **Flash:** A and B each 225940, +192 on the 225748 baseline (code +184, padding +8).
  - By function: now_us +98, note_live +56, cnc +16, tick_key, rf_off_pass and run +6 each, limits_step -4. That sums to +184.
  - Under 1 KB; 4746 under the 88 % cap.
- **check-flash-poll.py:** build.sh runs it under `set -eu`, so a passing line means it passed. Its own output is not in the rgate log; it is in fw-m4's local build log: 39 instructions, 20 cycles, on boot, A and B, for both routines.

## Content
- **602 N1, now_us.** It reads TIM6.SR.UIF between the TIM6 count and the second COUNTER load. If the ms did not step, UIF is set and the count is under 500, the reading moves to the next ms.
  - The interrupt (on_tick, priority 0) clears UIF before it steps COUNTER, and it runs whole as the thread sees it. So the thread never sees "COUNTER stepped, UIF still set", and the reading cannot be 1 ms late either.
  - A count of 500 or more with UIF set was read before the wrap: correct.
  - Body pinned.
- **602 N2, the first live gap.**
  - LimitsGap::step takes edge_us. The first live step after a stretch that was not live counts from the later of the previous step and the edge (a wrapping compare). Before any step, nothing is counted.
  - P2::note_live stamps the edge (telemetry::live_edge on backstop::now_us) on a rise to armed or keyed. It is called after the key path's stamps (cnc HighPriority, tick_key, rf_off_pass) and after a handled 7250 register packet, the only arm.
  - Host tests: from the arm, from the previous step, the first live step at the arm itself, and the re-arm.
  - Observation, not a note: if a disarm and a re-arm both fall between two note_live calls, was_live stays true and no new edge is stamped. The first gap then counts from the previous step, which is earlier than the re-arm. That over-reports, the safe side for a measure.
- **601 N1.** forbidden.rs a_tick_can_disarm_but_never_arm_601 checks:
  - one `.write_tx_arm(` in production code of radio, safety and board, in regmap.rs;
  - check_ticked and read_1027 name neither S7250 nor regport.
  - I also checked that register_packet's only caller is the 7250 branch of net::run's socket dispatch (net.rs 2574), outside check_ticked's call tree.
  - net.rs states why `armed` taken early can only be stale toward the stricter side.
- **600 N1.** ddc0_slot states the bound: 4 × 794 us of SPI plus up to three ticks, about twice that under 51 % DRDY load. That stays under 10 ms while each tick stays under about 0.6 ms loaded, and hp_gap_beside_us measures it on emu before a keying build.
- **596 N1.**
  - board/check-flash-poll.py finds each RAM routine's wait loop (the last backward branch), its IWDG feed (a store after #43690), and the shortest path head → feed → back-branch. It halves that path for the M7's dual issue and fails the build under MIN_POLL_CYCLES, read from flash_wait.rs.
  - A loop or feed it cannot find also fails the build (fail-closed). Pinned that build.sh calls it on boot, A and B.
  - flash_wait.rs states the stopped-counter bound: about 10 s at the fastest poll, 21.5 s at 43 cycles, about 180 s with the sampler on, of the order of 250 s on the core, then the IWDG 2 s after the give-up. The sum for the fastest case checks: 32 000 001 polls × 19.5 cycles at 64 MHz is 9.75 s.
  - The long sampler-on bound is a fault case (stopped CYCCNT) during a masked flash operation, which runs disarmed (601's store path).
- **598 N1.** 597's test doc is back above its own test.

## N1: show the flash-poll check's lines in the counted line
- The rgate log shows the flash totals but not check-flash-poll's six lines. The pass is implied by `set -eu`, but the figure (20 cycles against 16) is only in a local build log.
- Print them with the flash lines (or grep them into the log), so each counted line carries its own figure.
- Not blocking.

## Clean-room
Our own firmware's measures and build check. The timer, watchdog and flash names are cleared or part facts. No stock behaviour.
