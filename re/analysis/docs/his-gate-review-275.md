# HIS gate review 275: tb/v1.1 0e39deae..c8d12a65 (words matched by time and address)

Requested by openg7250 on 2026-12-23. One commit, c8d12a65, pushed. It answers review 274's
N1.

## Range checks
- 0e39deae (the cleared tb head, review 274) is an ancestor of c8d12a65. The range has one
  commit and no merges. origin/tb/v1.1 is c8d12a65. Author and committer are on8st.
- Nothing under product/spec changed. Two files changed, 16 lines in and 7 out:
  testbench/t_flash.py and unit/test_b5_22_bus.py (one new unit).
- Saved for the record: .work/clean-room/r275/tb.diff and msgs.txt.

## The change
- **runs_without_words** now always matches a run's program_word entries by time (the run's
  t_us to its t_end_us).
- Where the run gives an address, it also narrows them by address: a word whose address is in
  [address, address + len), or a word with no address.
- So a page programmed again later lends no words to an earlier run.
- The new unit: a run at 1000 us with one of its two words, and the same page's run at
  90 000 us with both. Only the first is a part.

## The four checks
- **Traceability:** no hardware statement.
- **Tags:** none claimed.
- **Indirect leaks:** none.
- **Safety under 0023 and 0025:** stricter. A run can only be satisfied by its own words, and a
  shortfall is a part, never a pass. Clean export 1754 OK; the model is unchanged.

## Scans
- **Token scan of the added lines:** no hits.
- **Commit-message scan:** no hits.

## Note (for emu ed82657c's review, not a finding)
- **N1:** emu's FLASH-model.md (review 256) says a program entry runs "from its first word's
  end of programming to its last word's". If a program_word entry's t_us is the word's first
  write, before its end, the run's first word would start just before the run's t_us and fall
  outside the time window.
  - That would make a complete run look short, which gives a part: the safe side, not a false
    pass.
  - At ed82657c's review I will check the word entry's t_us against the run's.

## Verdict
CLEARED, no findings. Review 274's N1 is closed. The cleared tb head is now c8d12a65.
