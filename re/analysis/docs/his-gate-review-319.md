# HIS gate review 319: spec/draft 3d005a3d..e6afe123

Requested by openg7250 on 2026-12-25. One pushed commit on the product side (the spec). It is
analysis text: the evidence pages' reference-model column is moved to tb's recount at tb/v1.1
57629d6d (rgate my362csg plain, my3ayoyf quiet for the timing rows).

## Range checks
- 3d005a3d, the cleared spec head, is an ancestor of e6afe123. origin/spec/draft is e6afe123.
- There is one commit and no merges. Author and committer are on8st.
- 2 files changed, 97 lines in and 60 out: m3-evidence.md and m4-evidence.md.
- Saved for the record: .work/clean-room/r319/diff.txt and msgs.txt.

## Clean-room scan
- The scan hits only the catalogue title of T-B10-L11 ("the HIS 85 safe state").
- The new text is written as test outcomes, in bench terms.
- There are no hits for "stock", "V1.0.1", "V2.0.1" or "factory".

## Checked against the rows file
The cited local copy is `.work/model-recount-57629d6d-rows.tsv`. I read it in the g7250-product
checkout: 432 rows, with columns U, L and S for 70476ff and 57629d6d.
- **openg7250's totals agree, counted by script** (pass, fail, skip, blocked):
  - unlocked (U at 57629d6d): 309, 1, 121, 1;
  - locked (L): 195, 0, 112, 125;
  - settle (S): 310, 3, 118, 1.
- **The four fails** are all marked "load":
  - T-B9-01 on U;
  - T-A3-02, T-B10-40 and T-B9-01 on S.

  The text says they pass in the quiet rerun my3ayoyf. I did not read that rerun.
- **The named rows match the file:**
  - T-A3-02, -53 and -57: skip at 70476ff, pass now (unlocked);
  - T-A3-13, -16 and -25: pass, now skip (unlocked); T-A3-13 passes on S;
  - T-A3-54 and -56: skip unlocked, pass on S;
  - T-B10-41, -42, -L01 and -L11: fail at 70476ff unlocked (by design), now skip;
  - T-B10-L07: now pass.

  T-A3-01 (fail at 70476ff in the file, skip now) is handled in its own cell, as "part at
  70476ff, as tb's results of 1 Dec give it; the rows file has fail there". That is said
  openly.

## Content
- **The inputs.** Each page names the jobs, the three variants with their options, and the
  rows file's path (local, not tracked). That meets the traceability asked in 306 N2.
- **m4.** Every result that counts is as at 70476ff: 39 pass, 10 part, 1 skip. The rows
  numbered since (T-B10-48 to -58) are listed per variant.
- **m3.** Sections 2, 3, 4, 6, 8 and 10 carry 57629d6d, with 70476ff where it differs. The open
  points are named and passed to tb:
  - the reasons for T-A3-13, -16 and -25 skipping;
  - whether T-A3-56's settle pass judges its part.
- No figure from the rerun is claimed.

## Notes
- **N1 (tb, outside these pages).** The rows file also shows T-B8-16 going from pass to skip
  unlocked (and skip on S), marked changed. It is not in these pages' sets, but it is the same
  kind of question as T-A3-13, -16 and -25: why a pass became a skip. That reason is worth
  asking of tb in the same request.

## Verdict
CLEARED, no findings. The totals agree with the rows file. The cleared spec head becomes
e6afe123.
