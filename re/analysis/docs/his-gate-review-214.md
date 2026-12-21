# HIS gate review 214: tb/v1.1 4fabc8b6..07296b30 (rewording)

Requested by openg7250 on 2026-12-21. This is the rewording that review 213 expected as
its own review. One commit, 07296b30, pushed.

## Range checks
- 4fabc8b6 is an ancestor of 07296b30. The range has one commit and no merges.
  origin/tb/v1.1 is 07296b30.
- Author and committer are on8st.
- Five files changed, 49 lines in and 50 out:
  - testbench/testbench/t_a3_81.py and t_emu_a3.py;
  - testbench/unit/test_a3_70_unkeyed.py, test_a3_81.py and test_emu_a3_whole.py.
- Nothing under product/spec.
- Saved for the record: .work/clean-room/r214/tb.diff and msgs.txt.

## The change
I read every changed line. Only docstrings, comments, check names and note text changed:
- "chain A bit 7" becomes hw.trace's SEND, or key.log's key with on 0 or 1.
- "drive DAC code (channel 1)" becomes "the drive code (hw.trace pa_dac)".
- "PA DAC bias channels 2, 7 and 8" becomes "the bias (hw.observe pa_dac.ch 2, 7, 8)".
- "chain A's output enable PA10" becomes "the TX low-pass relays' output enable
  (spi1_a.oe_PA10)".
- "chain B" becomes "the RX band-pass segment".
- The REDUCE-to-zero note now reads "the drive went to 0 at <t> us".

No executable line changed. CHAIN_A_SEND (0x80), BIAS (2, 7, 8), DRIVE_CH (1) and the
`ch[c - 1]` lookup keep their values. Only the comments on those lines changed. The four
unit asserts follow the new check names and note text, and assert the same things.

The remaining hardware words are hw.observe's and hw.trace's own field names
(spi1_a.oe_PA10, pa_dac, pa_dac.ch), the T/R pins (PF4, PF6, PC7, PH11, unchanged
context) and identifiers. All of them are bench-interface names or are cleared in HIS 85,
and none is new.

## The four checks
- **Traceability:** no new hardware statement. The text now refers to the fixture's
  fields, which in turn trace to HIS 85.
- **Tags:** none claimed.
- **Indirect leaks:** none. No stock item enters.
- **Safety under 0023 and 0025:** no behaviour change. openg7250 reports clean export
  1614 OK, and the model verdicts for T-A3-69 to -77 and -81 are unchanged, unlocked and
  locked.

## Scans
- **Token scan of the diff:** the hits are bias, latch, spi_byte, spi1_a.oe_PA10, pa_dac,
  CH394 and TX_STATE. These are fixture fields, HIS 85 names and the product's own names.
- **Commit-message scan:** DAC and SPI1, named as the words being replaced. No withheld
  stock item is described.

## Verdict
CLEARED, no findings. The cleared tb head is now 07296b30. With this, review 212's note
for tb is carried through the older helpers as well.
