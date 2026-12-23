# HIS gate review 276: tb/v1.1 c8d12a65..d7332394 (the run's window from emu's shape)

Requested by openg7250 on 2026-12-23. One commit, d7332394, pushed. It follows emu's answer to
review 275's N1.

## Range checks
- c8d12a65 (the cleared tb head, review 275) is an ancestor of d7332394. The range has one
  commit and no merges. origin/tb/v1.1 is d7332394. Author and committer are on8st.
- Nothing under product/spec changed. Two files changed, 18 lines in and 3 out:
  testbench/t_flash.py and unit/test_b5_22_bus.py.
- Saved for the record: .work/clean-room/r276/tb.diff and msgs.txt.

## emu's answer, and what it showed
- A program_word's t_us is its own end of programming.
- A "program" run has t_us (its first word's end) and t_last_us (its last word's), and no
  t_end_us. So every word lies in [t_us, t_last_us], and the concern in review 275's N1 does
  not arise.
- It did show that c8d12a65 read t_end_us, which is absent, and fell back to [t_us, t_us]. A
  multi-word run would then have been a part with its words unjudged.
- That is the safe side: never a pass, and never an open window. So it was no finding at 275,
  but it was wrong, and this commit corrects it.

## The change
- The window is [t_us, t_last_us]. For older entry shapes it falls back to t_end_us, then t_us
  alone.
- The count comes from the run's "words" field, else len/32 (at least one).
- The address match is kept.
- Units on emu's shape: a 3-word run that is complete gives no part, and one word missing gives
  a part. Another unit uses emu's real single-word pair.

## The four checks
- **Traceability:** no hardware statement.
- **Tags:** none claimed.
- **Indirect leaks:** none.
- **Safety under 0023 and 0025:** a run is judged complete only by its own words in its own
  window. A shortfall is a part. Clean export 1755 OK; the model is unchanged.

## Scans
- **Token scan of the added lines:** no hits.
- **Commit-message scan:** no hits.

## Verdict
CLEARED, no findings. Review 275's N1 is settled. The cleared tb head is now d7332394. At emu
ed82657c's review I will check that the entries are as tb reads them: t_us and t_last_us on
the run, words, and t_us on each program_word.
