# HIS gate review 262: spec/draft 3586205e..29b8cae3 and tb/v1.1 9f95c590..9edce6c8

Requested by openg7250 on 2026-12-22. One spec commit (29b8cae3) and two tb commits (d1e70da9,
9edce6c8), pushed. They follow emu's T-B5-22 run on 8b798c0d:
- gate closed: no drive over 2071 operations;
- gate open: 4 erases and 2059 program entries held, and 8 two-word program runs with 100 to
  125 bus cycles, only between their two words.

## Range checks
- 3586205e (the cleared spec head, review 258) is an ancestor of 29b8cae3, and 9f95c590 (the
  cleared tb head, review 260) of 9edce6c8. Neither range has a merge. origin/spec/draft is
  29b8cae3 and origin/tb/v1.1 is 9edce6c8. Author and committer are on8st.
- **Spec import (d1e70da9):** `git diff 29b8cae3 9edce6c8 -- product/spec` is empty.
- spec: CHANGELOG.md and network-interface.md, 11 lines in and 3 out. tb: t_flash.py, its unit
  file and the catalogue.
- Saved for the record: .work/clean-room/r262/spec.diff, tb.diff and msgs.txt.

## The change
- **spec 29b8cae3, B2.3 "during flash work":** the hold is per flash operation. STB and CMD are
  low from the start of each erase and each word program to the end of its programming.
  Between the word programs of one write the flash is idle and the processor runs, so bus
  cycles may run there. T-B5-22 is judged per erase and per word program.
- **tb 9edce6c8:**
  - With the gate open, the older fpga_bus field is no longer judged. There "not idle" meant
    STB driven low at the start, which is the hold itself, so it failed held operations.
  - Each erase and single word program is judged from fpga_bus_during.
  - A program entry longer than one 32-byte flash word covers a run of words. If it shows
    breaks or cycles, those may lie between two words, so it is a part that names them, never a
    fail and never a pass.
  - Gate closed is unchanged: no drive at all, in every entry.

## Is the per-operation reading safe?
- The purpose of B2.3's hold is that no FPGA bus cycle stays open across flash programming,
  when the processor may stall.
- Between two word programs the processor runs normally and any cycle completes, as at any
  other time. fw 8b798c0d's hold runs in the masked flash hook around each operation (review
  248), so this is what the code does.
- emu's run shows the bus cycles only in those gaps. The reading matches the purpose; it is
  not a relaxation of it.
- Until emu gives an entry per word, the multi-word entries stay parts, so T-B5-22's gate-open
  half cannot fully pass on such runs. That is the correct side.

## The four checks
- **Traceability:** no new hardware statement. STB (PE9), CMD (PE8) and PE0 to PE10 are HIS 80
  names. The 32-byte flash word is the H72x's 256-bit flash word, a public RM0468 fact.
- **Tags:** none claimed.
- **Indirect leaks:** none.
- **Safety under 0023 and 0025:** as above. Clean exports 1735 and 1741 OK, and the model
  passes.

## Scans
- **Token scan of the added lines:** PE0, PE8, PE9, PE10 and latch. All are cleared names.
- **Commit-message scan:** no hits.

## Verdict
CLEARED, no findings. The cleared spec head is now 29b8cae3 and the cleared tb head is
9edce6c8. emu's per-word entries come with its next commit, as an emu/bench review.
