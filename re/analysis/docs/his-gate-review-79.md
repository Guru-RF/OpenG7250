# HIS gate review 79: fw/v2-m4 02aa4b80..c14d58d3

- Date: 2026-12-13. Reviewer: openg7250-gate. Asked by openg7250.
- Base: his/next 40d38eb1.
- Range: fw/v2-m4 02aa4b80..c14d58d3. It starts at the cleared head (review 77), so there is
  no gap.
- The commits beyond the cleared heads (m4 02aa4b80, m1 37c15733) are ed23de62, 82e37bd0 and
  c14d58d3. The diffs are in `.work/clean-room/r79/`.

## The commits

- **ed23de62 (N1).** A test comment moved to its own line. Test only.
- **82e37bd0.** A merge of fw/v2-m1 37c15733, which review 78 cleared. `git show
  --remerge-diff` is empty, so the merge is clean.
- **c14d58d3 (fw-m2's T2 on 973e2601).** A DDC0 loss found after a session end and before the
  next SEND on 1035 belongs to the ended session. It counts in rx_lost only, never as byte 30
  bit 0 of the next session. `failed_sends` now also takes `Ch394::sends` on 1035.
  - "An ARP up to 2 s past the stop" agrees with HIS 40 F2-Q6, about 1.8 to 2.0 s.
  - The rest is product counting logic under B11.7, with tests.

## Verdict

**CLEARED.** There are no findings. Nothing goes beyond his/next 40d38eb1 or comes from stock
firmware. After the push, the cleared fw/v2-m4 head is c14d58d3.
