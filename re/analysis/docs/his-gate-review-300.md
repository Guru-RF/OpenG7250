# HIS gate review 300: tb/v1.1 f9969923..82797dde

Requested by openg7250 on 2026-12-25. Two pushed commits, product side (the bench):
- 2e9d5119 imports spec 8686ac46;
- 82797dde moves the emulator A3 rows to spec's SEND (77b16ffd to 8686ac46), which includes
  297 N1.

## Range checks
- f9969923, the cleared tb head, is an ancestor of 82797dde. origin/tb/v1.1 is 82797dde.
- There are two commits and no merges. Author and committer are on8st on both.
- 10 files changed, 276 lines in and 77 out.
- tb's product/spec equals spec 8686ac46 (`git diff 8686ac46 82797dde -- product/spec` is
  empty), so the import is exact.
- Saved for the record: .work/clean-room/r300/diff.txt and msgs.txt.

## Clean-room scan
- Outside product/spec, the hits are:
  - the catalogue's titles;
  - PC7, PF6, PH11 and PF4;
  - the hw.trace `gpio` event fields.
- These are cleared HIS 85 names. The lines are judged against their RX levels (`TR_RX`), which
  HIS 85 has as VERIFIED. "At TX" means only "not at RX": the PROBABLE transmit levels are not
  used as a target.
- The unit note "the latch clears key 0 and writes the relay word; the three lines back 1.06 ms
  later" describes our own image (dedd9601) on the emulator. It is not stock behaviour.
- The messages hit only the same names and "latch". There are no hits for "stock", "V1.0.1",
  "V2.0.1" or "factory".

## Content
- **SEND on the emulator.** trace.py's `send_line_changes` reads SEND as the joint state of PC7,
  PF6 and PH11:
  - asserted (1) when all three are at TX;
  - released (0) when all three are back at RX;
  - a mixed state changes nothing.

  PF4 is left out, as spec 8686ac46 says.
- **T-A3-76 (`band_change_order_lines`).** At each unkey:
  - SEND's release (all three back at RX) must come no earlier than t_rf_off after the RF off;
  - every relay of A3.9a must be in a strictly later write: the low-pass word (`relay_word`),
    and chain A's T/R bit 7 (rf.log `key` 0);
  - a move before the release, or at its t_us, fails. At one t_us the lines sort first, so the
    same write is caught;
  - while keyed, no `relay_word` moves;
  - a repeated value is not a move.

  The order at the key is a part until P-SYS-8, as the spec says.

  **297 N1 is closed.** The same-latch allowance is gone from the emulator path and from the
  model path (`band_change_order`).
- **T-A3-75.** SEND (the three lines) must be released before any relay move, in a later write.
  Without hw.trace, the check is a part.
- **T-A3-77.** SEND must be released by the time the class read-back answers.
- **T-A3-70.** The relays at the key are judged. Their order before SEND, and t_settle, are a
  part until P-SYS-8.
- **The model.** openg7250 reports that T-A3-76 now fails on the model (965 and 969, "a relay
  move in the same write as SEND's release"). The model's send is chain A bit 7, and it moves
  the relays in the same tick. That is the bench now matching the spec, not a bench error. The
  refmodel change comes in a later review:
  - a SEND line apart from bit 7;
  - the relays in a later write;
  - T-A3-80, -81, T-B10-13 and -73 moved to the three lines.

  Until then, tb/v1.1 has a known model fail on T-A3-76.
- **The units.** openg7250 reports units OK at 1815 and 1819, and says the removed asserts were
  replaced by stricter ones. I did not rerun the units.

## Verdict
CLEARED, no findings. 297 N1 is closed. The cleared tb head becomes 82797dde.

- **N1 (tb, not blocking).** `send_line_changes` records a release only after all three lines
  have been at TX together. Spec takes each of the three as SEND, so an image might key with
  only some of them at TX. All three back at RX is then still a release, but tb records none:
  - T-A3-76 would report "bit 7 released before SEND is back at RX" and fail on a false ground;
  - T-A3-75 and -77 would see no release.

  The fail is on the safe side, and HIS 85 has all four lines at TX when keyed (PROBABLE), so
  it should not occur. Still, the rule would be closer to the spec as: asserted when any of the
  three leaves RX, released when all three are back.
