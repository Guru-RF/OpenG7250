# HIS gate review 302: spec/draft be19c651..3f96443e (301 N1, N2 and the nit)

Requested by openg7250 on 2026-12-25. One pushed commit on the product side (the spec). It is
radio-plan text only.

## Range checks
- be19c651, the cleared spec head, is an ancestor of 3f96443e. origin/spec/draft is 3f96443e.
- There is one commit and no merges. Author and committer are on8st.
- 3 files changed, 8 lines in and 3 out: the radio-day checklist row, measurement protocols 0.7
  step 6, and CHANGELOG.md.
- Saved for the record: .work/clean-room/r302/diff.txt and msgs.txt.

## Clean-room scan
- The scan hits only the radio-day row and the CHANGELOG line, for the cleared HIS 85 names and
  "factory firmware" as the name of step 1a.
- The messages have no hits, and there are no hits for "stock", "V1.0.1" or "V2.0.1".

## Content
- **301 N1.** The radio-day row now reads: "Of step 1a only (a), one line following the SEND
  contact at both edges, is a hardware fact". It goes on: "(b) and (c) read from the factory
  firmware's edge order are its chosen sequence: the order and the times stay on the RE side, a
  function read from them is at most PROBABLE, and the order never reaches A3.9a". Step 3b's
  frame 0x80 is "this project's own test state, so it gives (c) as a hardware fact". **N1 is
  closed.**
- **301 N2.** "No change: not shown to be a T/R relay, and the PA enable not shown either"
  appears in the row and in protocols 0.7 step 6. A drop of the signal or a click on the
  antenna path shows a T/R relay. **N2 is closed.**
- **The nit.** The full stop is in place before "It goes". **The nit is closed.**
- The CHANGELOG line says the same, dated 2026-12-25.

## Verdict
CLEARED, no findings. 301 N1, N2 and the nit are closed. The cleared spec head becomes 3f96443e.
