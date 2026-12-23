# HIS gate review 277: tb/v1.1 d7332394..f148db07 (cpu.stall clearable)

Requested by openg7250 on 2026-12-23. One commit, f148db07, pushed.

## Range checks
- d7332394 (the cleared tb head, review 276) is an ancestor of f148db07. The range has one
  commit and no merges. origin/tb/v1.1 is f148db07. Author and committer are on8st.
- Nothing under product/spec changed. Two files changed, 39 lines in and 2 out:
  testbench/core.py (one line and a docstring) and unit/test_v1_11.py (3 units).
- Saved for the record: .work/clean-room/r277/tb.diff and msgs.txt.

## The change
- 'cpu.stall' is added to core.CLEARABLE, beside power.cut, flash.fault and cpu.fault.
- A stall that the test armed (any call but read or clear) and that has not fired is dropped at
  the test's end by `cpu.stall {clear: true}`, where the endpoint's fixture_options lists
  clear for it. This also happens after an error or a skip.
- Without that option, the runner notes that the stall may still fire.
- The units check that CLEARABLE holds it, that an armed stall in a raising test gets its
  clear, and that a read does not arm.

This matches emu's cpu.stall as cleared in review 256: `{clear: true}` alone drops an arm not
yet taken.

## The four checks
- **Traceability:** no hardware statement.
- **Tags:** none claimed.
- **Indirect leaks:** none.
- **Safety under 0023 and 0025:** runner hygiene only. An armed stall left over from a failed
  T-A3-82 cycle cannot fire in the next test, which would otherwise put PB14 low and reset in
  a test that did not ask for it. Clean export 1758 OK; the model is unchanged.

## Scans
- **Token scan of the added lines:** no hits.
- **Commit-message scan:** no hits.

## Verdict
CLEARED, no findings. The cleared tb head is now f148db07.
