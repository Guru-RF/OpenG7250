# HIS gate review 228: spec/draft d9f99571..6775dca2

Requested by openg7250 on 2026-12-22. Four commits: 2f746330 (0148 proposed), 1c05a693 (0148
accepted (c) by ON8ST and applied), 06f58d88 (0148 wording) and 6775dca2 (B10.5a item 4
editorial, and review 226's N1).

## Range checks
- d9f99571 (the cleared spec head, review 226) is an ancestor of 6775dca2. The range has four
  commits and no merges. origin/spec/draft is 6775dca2. Author and committer are on8st.
- Seven files changed, 214 lines in and 24 out:
  - decisions/0148 (new) and decisions/0147 (wording);
  - spec/network-interface.md, CHANGELOG.md, register-map.yaml and traceability-auto.md;
  - analysis/r1.0-pr-checklist.md.
- Saved for the record: .work/clean-room/r228/spec.diff and msgs.txt.

## The change
- **0148 (c), B10.7 item 1.** Keyed beside the owner's DUC stream, at a rate up to
  ddc0_keyed_max, DDC0 may wait one DDC0 packet period without a slot. After that it pauses
  as a planned pause:
  - its reader stops, and STREAM_STATUS shows reason 17, "I&Q not far enough ahead";
  - the pause ends when the DUC FIFO holds the slot's 5 ms margin again, at the unkey, or
    when the DUC stream ends;
  - its end skips as reason 15's does, without byte 30 bit 0, and is counted in neither
    rx_lost nor rx_late.
  
  Table B8-3 gets reason 17, and B4.8 (record 0xCF), D35, T-B6-09 and T-B10-58 follow.
- **B10.5a item 4 (editorial).** Once key-on has started A3.9a item 4's sequence, an iambic
  first element is sent whole. A paddle released during item 3's bounded wait forms no
  element. With iambic clear, a press released before RF is enabled sends nothing.
  T-B10-51 gets the three cases.
- **Review 226 N1, met:** A3.6 now cites "[HIS] HIS 90 row KH1, his/next since 458f9882" and
  says "the reset on the path of Unexpected stop ... without its pin step (the backstop moves
  no relay)". A3.9a item 1c cites the row the same way, and 0147 follows.

## The four checks
- **Traceability:** no new hardware statement. 0148's context names the sample-ready service
  and the FPGA bus reads as a share of the processor. That is the project's own emulator
  profile of its own image, not a hardware fact. The HIS references are to cleared rows.
- **Tags:** none claimed.
- **Indirect leaks:** none. No stock item in the text, the decisions or the messages.
- **Safety under 0023 and 0025:**
  - 0148 changes only how DDC0 waits and reports. DDC0 never takes a slot ahead of port 1029
    below the margin, so it still causes no DUC underflow.
  - The B10.5a reading sends a started element whole, within the 1 s cap. Unkeys, faults and
    the keyed timeout still end it as before.
  - A3.6's wording now matches the backstop design I accepted: no pin step, no relay move.

## Scans
- **Token scan of the added lines:** HIS 90 (the KH1 row cites), register, and one each of
  PB14, bias and latch in the 0147 wording. All are cleared names.
- **Commit-message scan:** HIS 90 and register.

## Verdict
CLEARED, no findings. Review 226's N1 is met. The cleared spec head is now 6775dca2.
