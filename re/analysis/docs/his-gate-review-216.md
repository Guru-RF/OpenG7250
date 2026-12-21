# HIS gate review 216: fw/v2-m4 943d0290..3556edf9

Requested by openg7250 on 2026-12-21. Two commits, c0919c61 and 3556edf9, pushed.

## Range checks
- 943d0290 is an ancestor of 3556edf9. The range has two commits and no merges.
  origin/fw/v2-m4 is 3556edf9.
- Seven files changed, 138 lines in and 13 out: board/app/src/main.rs, net.rs, p2.rs and
  wakes.rs; crates/layout/tests/forbidden.rs; crates/radio/src/mgmt.rs and
  crates/radio/tests/mgmt.rs.
- Saved for the record: .work/clean-room/r216/fw.diff and msgs.txt.

## The test run
- The full line ran on 61c99ac8 in g7250-fw-m4. That commit has tree fc069f65, the same
  tree as 3556edf9, so `git diff 61c99ac8 3556edf9` is empty. Only the commit text differs.
- rgate-test-61c99ac8.log: 294 "test result: ok", FAILED 0, FULL-LINE-OK 2, ten RUN and
  ten CLIPPY-OK, "rgate: ended DONE code 0", ==COMMIT== 61c99ac8.
- c0919c61 has no log of its own. It changes one doc comment and no code, and the run on
  the tip covers it.
- fullline-61c99ac8.out: app-a 228932 of 262144 (87.3 %), app-b 228964, from --repro.

## The change
- **c0919c61:** drive_level's doc comment now says which builds write the drive. Release
  and measurement builds write nothing. The emulator keying build writes byte 345, capped
  by P-PWR-1 at L, at its RF step. Text only. DAC channel 1 is pre-existing context and
  cleared in HIS 85.
- **3556edf9 (b), window_us:** a new Net::WindowUs holds the roll's own window, the value
  busy_net_us_ps already uses. It is stored before LAST_NET rolls over; a forbidden pin
  checks the order. PASSES goes from 13 to 14, and the name is added to PASS_NAMES.
- **3556edf9 (b'), KeyedLines:** the net task prints a line at each roll whose window saw
  P2's B9.4 "transmitting", and at the first roll after the unkey. Either rule's line resets
  it. I traced due and printed through the host test's cases: no line for a window that
  ended before the key, never two lines for one roll, and the first roll after the unkey
  gets one.
  - wakes::roll raises ROLLS last, with Relaxed ordering. That is enough here because roll
    runs in the main task and net::run runs on the same thread-mode executor (main.rs
    spawner), so neither preempts the other.
  - transmitting() becomes pub(crate) and does not change.
- **The bound (review 210 O1):** the u64::MAX line is about 1695 bytes. The bound goes from
  1750 to 1770 and the floor from 1650 to 1680. That still leaves room in the 2048-byte
  console ring.

## The four checks
- **Traceability:** no new hardware statement. Every name is the project's own firmware
  name or a spec term: byte 345, P-PWR-1, L and B9.4.
- **Tags:** none claimed.
- **Indirect leaks:** none. No stock item, value or sequence enters.
- **Safety under 0023 and 0025:** the change is a diagnostic only. The drive, the key path
  and the unkey path are unchanged. Keyed lines only add console output, and the bound test
  keeps each line inside the ring.

## Scans
- **Token scan of the diff:** no hits.
- **Commit-message scan:** no hits.

## Open
- **Review 210 O1:** ring fill at a commanded reset, now against the 1770 bound. Keyed
  lines now come once a second while keyed, so the count should read the fill during a
  keyed stretch as well as at the reset.
- **Review 210 O2:** read drdy_serves_ps and wake_exti_ps per window_us in the next count.

## Verdict
CLEARED, no findings. The cleared fw/v2-m4 head is now 3556edf9.
