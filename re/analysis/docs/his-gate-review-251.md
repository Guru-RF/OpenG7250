# HIS gate review 251: spec/draft ca705c12..7958c472

Requested by openg7250 on 2026-12-22. Two commits, daa8e4b7 and 7958c472, pushed.

## Range checks
- ca705c12 (the cleared spec head, review 245) is an ancestor of 7958c472. The range has two
  commits and no merges. origin/spec/draft is 7958c472. Author and committer are on8st.
- Three files changed, 26 lines in and 12 out: analysis/r1.0-pr-checklist.md,
  spec/CHANGELOG.md and spec/network-interface.md.
- Saved for the record: .work/clean-room/r251/spec.diff and msgs.txt.

## The change
- **daa8e4b7:** the checklist's TX lock audit line is closed with review 246 (fw 3dc9ce64),
  and the as-of line moves to 3dc9ce64.
- **7958c472 (editorial):**
  - **B2.3 "during flash work":** STB (PE9) and CMD (PE8) are low from the start of every
    erase or program to its end. "Low is their inactive level because both are active-high
    strobes ([HIS] HIS 80 F4-Q1, MEDIUM)". That polarity is a precondition of opening the
    gate.
  - **T-B5-22:** it names erases and programs. The gate-closed case means no drive on PE0 to
    PE10 over each operation. The gate-open case runs on the emulator DDC0 build, not the
    reference model. Both are judged per operation from the emulator's flash-log bus field,
    and a missing field is a part.

This matches fw 8b798c0d (review 248), tb ad519e87 (review 250) and my B2.3-ab answer.

## The four checks
- **Traceability:** the one hardware statement, the strobe polarity, is cited as HIS 80 F4-Q1
  with its tag MEDIUM, as cleared. PE0, PE8, PE9 and PE10 are HIS 80's pins. The text does not
  claim the polarity is confirmed; the HIS 90 F4-Q1 capture still settles it before the
  permit (206 O2).
- **Tags:** HIS 80's MEDIUM is carried. Nothing is raised.
- **Indirect leaks:** none.
- **Safety under 0023 and 0025:** a wrong polarity cannot open the gate, and the test judges
  per operation with no default pass.

## Scans
- **Token scan of the added lines:** HIS 80, PE0, PE8, PE9, PE10, latch, PB14 and TIM7 (the
  last two in the checklist). All are cleared names.
- **Commit-message scan:** HIS 80, PE0, PE10 and TIM7.

## Verdict
CLEARED, no findings. The cleared spec head is now 7958c472.
