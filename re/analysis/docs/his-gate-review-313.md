# HIS gate review 313: spec/draft 15c9968b..83104412

Requested by openg7250 on 2026-12-25. One pushed commit on the product side (the spec). It
updates release notes section 6 and checklist sections 3 and 5 at fw/v2-m1 9028cc17.

## Range checks
- 15c9968b, the cleared spec head, is an ancestor of 83104412. origin/spec/draft is 83104412.
- There is one commit and no merges. Author and committer are on8st.
- 2 files changed, 19 lines in and 7 out.
- Saved for the record: .work/clean-room/r313/diff.txt and msgs.txt.

## Clean-room scan
- The scan hits only the cleared names: PC7, PF6, PH11, HIS 40, and "the SWR register".
- There are no hits for "stock", "V1.0.1", "V2.0.1" or "factory".

## Content
- **Cut 0 (52fd8237).** The SWR register's square root in u64, the registers built only for the
  published reading, and about 800 bytes less flash. This matches review 311.
- **9028cc17.** The keyed interval from the key sequence's first step (db509927), so reason 15
  and 1029's lead start there. Chain A is written only after PC7, PF6 and PH11, checked at
  build. This matches review 312.
- **0152's state.** "fw-m4's estimate for the cuts so far is about 4.7 % of the keyed second
  that can be counted (6 to 7 % with HIS 40 and T7), the margin itself to be measured on the
  next count; below 10 %, 0152 (b) goes to ON8ST". This is labelled as fw-m4's estimate, and the
  measurement is left to the count, as openg7250's note asks. It matches 0152's Decision item 2
  and the gate's cost notes, with the overlap taken out.
- **Checklist section 5.** fw/v2-m1 is at 9028cc17. 303 N1's wording and the chain A order
  check are in 9028cc17. Correct.
- No figure from the rerun is claimed.

## Notes
- **N1 (spec, wording, not blocking).** "T7" is a label from fw-m4's private report, which
  readers of the release notes and checklist do not have. Name what it is instead, for example
  "and the ADC reading started a tick earlier, itself a spec question". "Estimate" could also
  read "static estimate on our own image", to make the kind plain.

## Verdict
CLEARED, no findings. The cleared spec head becomes 83104412.
