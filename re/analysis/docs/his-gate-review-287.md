# HIS gate review 287: fw/v2-m4 95e781b2..6185106c

Requested by openg7250 on 2026-12-25. Five commits, pushed, product side (the firmware). Each
one fixes the image after a finding of the count on fw/v2-m1 dedd9601:
- 68872e55: the keyed-stall backstop tripped falsely in the firmware's own wait for RF gone;
- 8076a607: T-A3-76, no relay moves while SEND is asserted at an unkey;
- f2d99291: T-A3-79, unkey reason 5 for a key that fails at its key;
- 2927adea: T-B10-51, the keyer timer's mirror is read after TIM7's step;
- 6185106c: T-B9-01, every keyed check of 1027 is a status check too.

The range starts at 95e781b2. Review 286 covered 7fba7df5..95e781b2, and its F1 is closed by
review 288 (spec 86d2685a), so 95e781b2 stands as it is.

## Range checks
- 7fba7df5 (the cleared m4 head) is an ancestor of 95e781b2, and 95e781b2 is an ancestor of
  6185106c. The range has five commits and no merges. origin/fw/v2-m4 is 6185106c. Author and
  committer are on8st on all five.
- 15 files changed, 319 lines in and 13 out.
- Saved for the record: .work/clean-room/r287/diff.txt and msgs.txt.

## Full line
Each commit has its own log in g7250-fw-m4 .work/logs, rgate-test-<id>.log, at that commit
itself. For each of 68872e55, 8076a607, f2d99291, 2927adea and 6185106c the log shows:
- 315 "test result: ok", FAILED 0, FULL-LINE-OK 2;
- eleven ==RUN== and eleven CLIPPY-OK;
- "rgate: ended DONE code 0", and ==COMMIT== with the commit's own id.

## The fixes against the spec
- **68872e55, the backstop (A3.6 "Stall while keyed", 0147 (b), KH1).**
  - `rf_off_pass` now stamps the backstop as the normal pass does: `stamp_key` after the key
    path's tick, and `stamp_tick` after the limits step.
  - After the disarm the key path is not keyed, so the backstop stands down for the wait.
  - The stamps come only from the wait's own steps. If the wait stops stepping while the key
    path is still keyed, the stamps stop and the backstop trips at its bound on TIM6, as 0147
    (b) intends. The host test shows all three cases: a stepping wait, the old frozen path, and
    a stalled wait.
  - The wait for RF gone stays bounded by `t_reset_wait` (A3.9a item 1a), and the backstop's
    own bound is unchanged. KH1 stays a radio check, as the checklist says.
- **8076a607, T-A3-76 (A3.9a items 1 and 4).**
  - While the board's unkey run has not yet released SEND, `Relays::rf_gone` answers false, so
    every relay command waits.
  - The key path sets the hold before every relay poll, at a receive-state change, and at a
    key edge.
  - In the pass, the tick (which ends the unkey run) comes before the relay poll, so the relays
    move in the same pass that releases SEND, after it. This is the order of spec b8e73ab9's
    row, cleared in review 285.
  - The hold only delays relay moves. A hold that stays set moves no relay, which is the safe
    side.
  - `unkey_pending` joins the forbidden test's list of Keyer hooks.
- **f2d99291, T-A3-79.** A key that fails at its RF step with its request still held is marked
  for one pass. The fault entry's arm drop at the next pass's start then reports unkey reason 5.
  A released request sets no mark. The RF and fault behaviour is unchanged: only the reported
  reason is new.
- **2927adea, T-B10-51.**
  - On a change, `cw_timer::sync` pends TIM7, runs DSB and ISB, then reads the mirror under the
    lock. So the key path sees the keyer as TIM7's step left it.
  - This relies on TIM7 preempting the caller. I checked the context: `cw_sync` is called only
    from the key path. The key path runs in the net task, which runs on the main thread-mode
    executor. TIM7 is at priority 2. The only interrupt executor, the TX path check, runs at
    priority 6 and does not call the key path. See N1.
- **6185106c, T-B9-01 (0139).** `read_1027` now calls `status_keyed` after `status_check`. The two
  exclude each other. The status clock's schedule is unchanged.
- The two flash savings, `Config::decode_or_default` and `Session::register_destination` out of
  line, have the same results and are off the DRDY path and the safety tick. Release slot A is
  227756 at 6185106c.

## Clean room
- No HIS fact is added.
- TIM6, TIM7, PB14 and the DAC channels are the firmware's own resources. They were already in
  the fw code (the backstop, `cw_timer.rs`) and in the spec (PB14 in A3.9a 1c).
- The count figures in the commit messages (0.01 ms, 829 relay moves, 2.276 ms) are emulator
  results in bench terms.
- No stock behaviour is described.
- **Token scan:** TIM7, DSB and ISB (the firmware's own timer and barriers), "latched", and
  "register map" (the spec's). Nothing else.
- **Commit-message scan:** MHz (a test frequency of 14.2 MHz), PB14, TIM6, TIM7, latch, and
  register. All are the firmware's own resources or the spec's terms.
- **Stock words:** "Factory configuration" only, in an unchanged context line of `payload.rs`
  (Table A1-4).
- **Safety under 0023 and 0025:**
  - All four fixes move toward the spec. The relays wait for SEND's release, the backstop still
    catches a stalled wait, the fault reason is now reported, and the status check comes sooner.
  - No bootloader, option byte or EEPROM write.

## Findings
None.

## Notes
- N1: 2927adea's fix holds only while `cw_sync` runs below TIM7's priority (now thread mode).
  The build check asserts the pend, the barriers and the read order, but not the caller's
  context. If the key path ever moves into an interrupt executor at priority 2 or more urgent,
  the old stale mirror comes back silently. That is not a safety issue: a CW element is cut
  short, never lengthened. A build check that `cw_sync` has no interrupt-context caller would
  make it hold. This is for fw-m4, and it is not a condition of this review.

## Verdict
CLEARED, no findings. With review 288 closing 286 F1, the cleared m4 head is 6185106c.
