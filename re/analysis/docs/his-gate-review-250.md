# HIS gate review 250: tb/v1.1 cdb27b96..ad519e87 (T-B5-22's bus check)

Requested by openg7250 on 2026-12-22. One commit, ad519e87, pushed.

## Range checks
- cdb27b96 (the cleared tb head, review 247) is an ancestor of ad519e87. The range has one
  commit and no merges. origin/tb/v1.1 is ad519e87. Author and committer are on8st.
- Nothing under product/spec changed. Two files changed, 147 lines in and 3 out:
  testbench/t_flash.py and unit/test_b5_22_bus.py (9 units).
- Saved for the record: .work/clean-room/r250/tb.diff and msgs.txt.

## The change
T-B5-22 judges the bus across flash work from flash.log's new per-operation field
fpga_bus_during. emu adds it in 6f5a2be7: the FPGA model keeps the bus state at every port
write, an erase from start to end and a program from its first to its last word.
- **Gate open (emu-ddc0):** STB and CMD must be low from start to end with no break
  (low_held_start, low_held_end, low_breaks 0), and bus_cycles must be 0.
- **Gate closed (emu-keys, repro):** no drive on PE0 to PE10 over any operation (driven_start,
  driven_end, drive_starts).
- It is a part, never a pass, where no entry carries the field, where some lack it, or where
  there is no operation. Time between operations is not judged, because the gpio trace only
  samples.

This is the check I set out for review 248: the hold only with the gate open, no bus cycle
across flash work, and the gate-closed case driving none of PE0 to PE10.

## The four checks
- **Traceability:** no new hardware statement. STB, CMD and PE0 to PE10 are HIS 80 names. The
  low level is HIS 80 F4-Q1's polarity, as review 248 uses.
- **Tags:** none claimed.
- **Indirect leaks:** none.
- **Safety under 0023 and 0025:** test judging only. A missing field is a part, never a pass.

## Scans
- **Token scan of the added lines:** PE0, PE10, latch ("frame latched") and gpio. All are
  cleared names.
- **Commit-message scan:** PE0, PE10 and latch.

## Note (not a finding)
- **N1:** the judged field comes from emu 6f5a2be7, which is not pushed and not yet reviewed.
  The cleared emu/bench head is 58fb76a5 (review 230). That FPGA model change comes to me as
  an emu/bench review before a T-B5-22 result on it counts. Until then, tb's code is cleared
  as written, against the field's documented meaning.

## Verdict
CLEARED, no findings. The cleared tb head is now ad519e87.
