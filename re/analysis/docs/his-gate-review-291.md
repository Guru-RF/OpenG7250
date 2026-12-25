# HIS gate review 291: spec/draft 7a312051..617728e1

Requested by openg7250 on 2026-12-25. One editorial commit, pushed, product side (the spec):
T-B6-09's marks now follow Table M-6 and B11.7 (0130).

## Range checks
- 7a312051 (the cleared spec head, review 289) is an ancestor of 617728e1. The range has one
  commit and no merges. origin/spec/draft is 617728e1. Author and committer are on8st.
- 2 files changed, 6 lines in and 1 out: a CHANGELOG line, and row T-B6-09.
- Saved for the record: .work/clean-room/r291/diff.txt, msgs.txt and ni-base.md.

## The row against the spec
- The base row asked for every loss in `rx_lost` and `rx_late`, and failed a run when "a
  counter does not rise". Table M-6 defines `rx_late` as late services of the sample-ready
  signal only (B11.7, 0130). T-B11-18 already expects a forced overrun at the transmit buffer to
  raise `rx_lost` and leave `rx_late`. So the base row was stricter than the table, and wrong
  for a send-side loss.
- The new row says that every loss raises `rx_lost`, that a loss from a late service also raises
  `rx_late`, and that a send-side loss raises `rx_lost` alone. A run fails when `rx_lost` does
  not rise with a loss. "No counter rise without a skip" stays, so a counter that rises without
  a marked loss still fails.
- A3.10's shed at 192 ksps ("byte 30 bit [0], the sequence skip, `rx_lost`, `rx_late`") stays
  consistent: a shed sample-ready edge is a late service.
- T-B10-55 to -57 take it through "the marks of T-B6-09", as the CHANGELOG says. No row text of
  theirs changes.

## Clean room
- No new HIS fact. The row restates Table M-6 and B11.7.
- No stock behaviour is described.
- **Token scan:** row T-B6-09, from the CH394 and the 64 MHz core already in it. Nothing new.
- **Commit-message scan:** no hits.
- **Stock words:** none.
- **Safety under 0023 and 0025:** unchanged.

## Findings
None.

## Notes
- N1: the row's example of a send-side loss, "DDC0 giving way for the bus", is not a loss that
  the spec names elsewhere:
  - keyed, B10.7 item 1 makes a wait of DDC0 either lossless (shorter than a packet period) or
    a planned pause (reason 17, unmarked);
  - unkeyed, item 2 gives DDC0 the bus first.

  The other example, a packet dropped at a full transmit buffer, is T-B11-05's and T-B11-18's.
  The rule holds either way. Spec could drop the first example or name the case it means, at its
  next edit of the row.

## Verdict
CLEARED, no findings. The cleared spec head is 617728e1.
