# HIS gate review 77: fw/v2-m4 7d28b1cc..02aa4b80

- Date: 2026-12-13. Reviewer: openg7250-gate. Asked by openg7250.
- Base: his/next 40d38eb1.
- Range: fw/v2-m4 7d28b1cc..02aa4b80. It starts at the cleared head (review 74), so there is
  no gap.
- The commits beyond the cleared heads (m4 7d28b1cc, m1 0c5ea3ce) are 973e2601 and 02aa4b80.
  The diffs are in `.work/clean-room/r77/`.

## 973e2601 (fw-m2's T1 on a9384502)

A SEND that ends by TIMEOUT now counts in `Ch394::timeouts`, whichever read finds it: the send
behind it, or the net loop's send watch. The DDC0 path counts every packet lost after a send
took it through `accepted_lost` (failed transfers plus TIMEOUTs). Each such loss goes into
rx_lost and byte 30 bit 0, once.
- A forbidden.rs pin checks the board text.
- The model test covers both read orders.

TIMEOUT as an unanswered ARP is HIS 40 F2-Q6, already cited. The rest is product counting
logic under B11.7 and B5.8. No new hardware fact enters.

## 02aa4b80

This merges fw/v2-m1 d7e04be8, which review 76 cleared. `git show --remerge-diff` is empty,
so the merge is clean.

## Verdict

**CLEARED.** There are no findings. Nothing goes beyond his/next 40d38eb1 or comes from
stock firmware. After the push, the cleared fw/v2-m4 head is 02aa4b80.
