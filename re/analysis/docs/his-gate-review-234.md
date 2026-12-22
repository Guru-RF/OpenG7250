# HIS gate review 234: fw/v2-m4 40c3ac76..dd920ac1

Requested by openg7250 on 2026-12-22. Two commits, bd24f0e1 and dd920ac1, pushed on top of
40c3ac76.

40c3ac76 was reviewed in full in review 231, with one finding, F1, whose fix is review 232.
This review covers only the two commits after it. The cleared fw/v2-m4 head stays b6fb91b3:
dd920ac1 contains 40c3ac76, so it becomes a cleared head only once review 232 clears F1.

## Range checks
- 40c3ac76 is an ancestor of dd920ac1. The range has two commits and no merges.
  origin/fw/v2-m4 is dd920ac1. Author and committer are on8st.
- Nine files changed, 241 lines in and 13 out: board/app/src/p2.rs; crates/radio ddc.rs,
  stream.rs and tests; crates/safety keypath.rs and its tests; forbidden.rs.
- **Logs, one per commit:**
  - bd24f0e1: 294 ok, FAILED 0, FULL-LINE-OK 2, ten RUN and ten CLIPPY-OK, DONE code 0,
    ==COMMIT== bd24f0e1. Slot A 227180.
  - dd920ac1: the same counts, ==COMMIT== dd920ac1. Slot A 227084 (86.6 %).
- Saved for the record: .work/clean-room/r234/fw.diff, msgs.txt and keypath.rs (at
  dd920ac1).

## The change
- **bd24f0e1 (0148 (c), spec 06f58d88):** ddc::MarginWait, judged at each tick in
  P2::margin_wait_tick.
  - Keyed beside a running DUC stream, with DDC0 running and the DUC FIFO below the slot's
    margin, DDC0 enters reason 17 after one DDC0 packet period. Its reader stops.
  - The pause exits when keyed_slot_allowed holds again, at the unkey, or at the stream's end.
  - The end-of-pause skip is reason 15's, with no byte 30 bit 0 and nothing in rx_lost or
    rx_late.
  - The duc() site pin goes from 12 to 13. It reads the FIFO length under the existing DUC
    lock.
- **dd920ac1 (B10.5a item 4, spec 6775dca2):** KeyPath latches first_press only in iambic
  mode, and only while key_wait == Some(Cwx), the board's key sequence (A3.9a item 4).
  - Item 3's relay wait latches nothing, and neither does a straight key.
  - The latched press keeps the key request, and is applied as the first element at the
    key's first step when the keyer feeds and is not blocked.
  - The latch is cleared in cancel_relay_wait, at give-up, at refusal, in end() and in
    unkey(). I checked every clear point in keypath.rs at dd920ac1.
  - The host tests cover a whole dot and dash from the key, a straight key given up, and a
    dropped key that clears the latch.

## The four checks
- **Traceability:** no hardware statement. "latch" in the scan is the key path's first-press
  latch, not a hardware latch.
- **Tags:** none claimed.
- **Indirect leaks:** none.
- **Safety under 0023 and 0025:**
  - Reason 17 changes only DDC0's reading and status. DDC0 still takes no slot ahead of port
    1029 below the margin.
  - The first-press latch only keeps one element, of known length, within a key already
    under way. Every unkey, refusal and drop clears it, and the key conditions of A3.1a are
    still judged as before.

## Scans
- **Token scan of the added lines:** latch (the key path's first-press latch).
- **Commit-message scan:** latch and register.

## Verdict
CLEARED, no findings, for bd24f0e1 and dd920ac1. The cleared fw/v2-m4 head stays b6fb91b3
until review 232 clears 231's F1. dd920ac1, or the fix on top of it, then becomes the cleared
head.
