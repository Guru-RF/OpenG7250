# HIS gate review 247: tb/v1.1 cf500167..cdb27b96

Requested by openg7250 on 2026-12-22. Two commits, 789db56e and cdb27b96, pushed.

## Range checks
- cf500167 (the cleared tb head, review 241) is an ancestor of cdb27b96. The range has two
  commits and no merges. origin/tb/v1.1 is cdb27b96. Author and committer are on8st.
- Nothing under product/spec changed. Five files changed, 232 lines in and 13 out:
  - testbench: t_a3_82.py, t_b10_more.py, t_linklocal.py and t_stale.py;
  - unit/test_skips_f7a8.py (11 units).
- Saved for the record: .work/clean-room/r247/tb.diff and msgs.txt.

## The change
- **789db56e:** review 241's N1 is written at T-A3-82's packet bound, as a comment only.
- **cdb27b96:** three skip reasons of the f7a89436 count are closed.
  - **T-A1-10 and T-A1-73 (link-local by "conflicts too"):** static A is defended by
    arp.peer, and a conflict is raised on static B. Judged: a link-local address that is
    neither, and the conflict logged. Without arp.peer or ip.conflict it is a part.
  - **T-A1-92:** the full sector is filled to one SET_CONFIG short, and the starts'
    boot-counter writes fill the rest within 12 tries.
  - **T-B10-13:** on the emulator, where rf.log has no send event, SEND is read from
    hw.trace's SEND bit of each latched chain A frame. It is judged as on the model, and a
    note names the source.
  
  Each row keeps its other parts.

## The four checks
- **Traceability:** no new hardware statement. The SEND bit comes from hw.trace's helpers
  (trace.SEND_BIT, trace.chain_a_frames), whose terms were cleared from HIS 85 in reviews 212
  to 214. The unit fake uses SPI1 and PA11 for chain A, as cleared. The 169.254 addresses are
  link-local protocol values.
- **Tags:** none claimed.
- **Indirect leaks:** none.
- **Safety under 0023 and 0025:** test judging only. Each change turns a skip into a judged
  result or a part, never a pass by default.

## Scans
- **Token scan of the added lines:** latch, gpio, PA11, SPI1 and bias, as above.
- **Commit-message scan:** no hits.

## Verdict
CLEARED, no findings. Review 241's N1 is recorded in the test. The cleared tb head is now
cdb27b96.
