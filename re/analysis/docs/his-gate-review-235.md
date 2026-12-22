# HIS gate review 235: tb/v1.1 820008c7..7607667e

Requested by openg7250 on 2026-12-22. Five commits, from the last cleared tb head 820008c7
(review 222).

## Range checks
- 820008c7 is an ancestor of 7607667e. The range has five commits and no merges.
  origin/tb/v1.1 is 7607667e. Author and committer are on8st.
- **Spec imports:**
  - 8e6929fb: `git diff 06f58d88 8e6929fb -- product/spec` is empty.
  - fc54ea46: `git diff 6775dca2 fc54ea46 -- product/spec` and `git diff 6775dca2 7607667e
    -- product/spec` are both empty.
  - Both spec heads were cleared, in reviews 228 and 226.
- **tb code:** t_0142.py, t_b10_more.py, t_cw.py, t_emu_b10.py and t_radio_bodies.py, with
  their units. The catalogue is rebuilt.
- Saved for the record: .work/clean-room/r235/tb.diff and msgs.txt.

## The change
- **7d569d52 (0148 (c)):**
  - The model and the rows judge the reason 17 pause as a planned pause, with no loss
    counted, and the resume when the I&Q moves ahead. A rate above the field is still reason
    15.
  - T-B10-58 gets low, resume and above-field runs.
  - T-B6-09's keyed case feeds iq_feed for 0.5 s before the key, and judges the lead from the
    DUC depth in status bytes 35-36 (at least 960 samples, 5 ms at 192 ksps).
  - armed_owner sets DDC0's rate before the arm, as 0144 requires. A rate set while armed is
    held.
- **2d90bb22 (T-B10-51, B10.5a item 4):**
  - (1) An iambic 10 ms dot inside the key sequence gives one 60 ms +-1.2 ms mark from RF
    enabled.
  - (3) With iambic clear, the same press gives no RF.
  - T-A3-51's comment and unit follow spec's reading.
- **7607667e:** T-B10-58's precondition (the DUC FIFO not held under 5 ms) is retried, then
  ends in a runner fault, never a fail.

## The four checks
- **Traceability:** no new hardware statement. The tb code uses only bench and protocol terms
  (status bytes, key.log, cw.log, rf.log, iq_feed). The PB14, DAC and latch hits are all in
  the catalogue's copy of the imported spec rows, which were cleared.
- **Tags:** none claimed.
- **Indirect leaks:** none.
- **Safety under 0023 and 0025:** test placement and judging only. The new checks are
  stricter: a whole first element, no RF for a short straight-key press, and the lead
  judged. Clean exports 1658 to 1674 OK.

## Scans
- **Token scan of the added non-spec lines:** PB14, DAC and latch in the catalogue (the
  imported rows), and one 0xFFFFFFFF in t_0142.py, a 32-bit sequence-number mask.
- **Commit-message scan:** no hits.

## Verdict
CLEARED, no findings. The cleared tb head is now 7607667e.
