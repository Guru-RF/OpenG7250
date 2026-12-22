# HIS gate review 240: fw/v2-m4 69daadda..423ab3e1

Requested by openg7250 on 2026-12-22, together with review 239. One commit, 423ab3e1,
pushed. It answers review 232's N1.

## Range checks
- 69daadda (the cleared fw/v2-m4 head, review 238) is an ancestor of 423ab3e1. The range has
  one commit and no merges. origin/fw/v2-m4 is 423ab3e1. Author and committer are on8st.
- Two files changed, 12 lines in and 7 out: board/app/src/main.rs and
  crates/layout/tests/forbidden.rs.
- rgate-test-423ab3e1.log: 294 "test result: ok", FAILED 0, FULL-LINE-OK 2, ten RUN and ten
  CLIPPY-OK, "rgate: ended DONE code 0", ==COMMIT== 423ab3e1. Slot A 227980 (87.0 %).
- Saved for the record: .work/clean-room/r240/fw.diff and msgs.txt.

## The change
- irq_priorities_check now runs at every roll from the second on (once a second, in the main
  task), not only at roll 2. A line that embassy enables later, at its first use, is caught
  within a second.
- A static SEEN reports the first offending line once. raise_internal latches
  INTERNAL_ERROR irq-priority.
- The pin follows, and asserts exactly one call site.

## The four checks
- **Traceability:** no hardware statement. It only reads NVIC ISER and IPR.
- **Tags:** none claimed.
- **Indirect leaks:** none.
- **Safety under 0023 and 0025:** a wrong priority now raises the class 2 fault within a
  second of the line's enable. That unkeys and refuses any arm, which is the safe side. The
  cost is 256 register reads a second in the main task.

## Scans
- **Token scan:** no hits in the added lines beyond NVIC and register names.
- **Commit-message scan:** none beyond the same names.

## Verdict
CLEARED, no findings. Review 232's N1 is closed. The cleared fw/v2-m4 head is now 423ab3e1.
