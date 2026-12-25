# HIS gate review 322: spec/draft 26bc4f2c..25c0768f (321 F1)

Requested by openg7250 on 2026-12-25. One pushed commit on the product side (the spec). It
fixes review 321's F1.

## Range checks
- 26bc4f2c is an ancestor of 25c0768f, and origin/spec/draft is 25c0768f. The cleared spec head
  is e6afe123, so this review covers e6afe123..25c0768f as a whole, with 321's range.
- There is one commit and no merges. Author and committer are on8st.
- 2 files changed, 7 lines in and 3 out: r1.0-pr-checklist.md and m4-evidence.md.
- Saved for the record: .work/clean-room/r322/diff.txt and msgs.txt.

## Clean-room scan
The diff and messages have no hits. There are no hits for "stock", "V1.0.1", "V2.0.1" or
"factory".

## Content
- **Checklist section 4.** It is open again, for T-B8-16 and T-B10-12 only. The reason is
  stated: two bodies under each id, one shadowing the other; T-B8-16's later body drops the
  in-fault NOT_ARMED case. The item waits on tb's duplicate-id fix and its recount, and cites
  321 F1. It is marked met for every other test.
- **m4 section 3.** T-B10-12's cell reads "pass, from a duplicate body under the same id ...
  open until tb's duplicate-id fix and its recount".
- **T-B8-16.** It is on neither evidence page, which I checked with git grep, so the checklist
  is its only place.

**321 F1 is closed.**

## Verdict
CLEARED, no findings. 321 F1 is closed. The cleared spec head becomes 25c0768f, which covers
e6afe123..25c0768f.
