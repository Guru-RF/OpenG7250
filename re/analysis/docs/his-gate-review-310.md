# HIS gate review 310: spec/draft 897ce5ff..15c9968b

Requested by openg7250 on 2026-12-25. One pushed commit on the product side (the spec). It is
analysis text: the older sections of m3-evidence.md and m4-evidence.md are brought up to the
dedd9601 count.

## Range checks
- 897ce5ff, the cleared spec head, is an ancestor of 15c9968b. origin/spec/draft is 15c9968b.
- There is one commit and no merges. Author and committer are on8st.
- 2 files changed, 152 lines in and 117 out. 109 table rows change, each gaining a
  dedd9601 column.
- Saved for the record: .work/clean-room/r310/diff.txt and msgs.txt.

## Clean-room scan
- The scan hits only catalogue titles: band frequencies (7.1 and 14.2 MHz), the Alex word, and
  "the HIS 85 safe state".
- The new text is in bench terms.
- There are no hits for "stock", "V1.0.1", "V2.0.1" or "factory".

## Content
- **m3 section 3 (58 tests) and m4 section 3 (50 tests).** Each gets a dated note and an
  emulator column for the dedd9601 count, beside the model's 70476ff.
  - Needs-radio rows are marked "not in the count".
  - The model column waits on tb's recount.
  - The rerun on 6185106c or later replaces the emulator column.
- **m3 section 9, the count by chapter.** I summed the table with a script. Pass 237, fail 18,
  skip 40, blocked 24, error 4, which is 323 in all and equals its total row. The A2, A3, B5,
  B9, B10 and B11 rows agree with the per-row lists of 306 and 308:
  - A2 and A3: 29 pass;
  - B5 and B11: 27 pass;
  - B10: 20, 7, 2 and 5;
  - B9: 4, 1 and 1.
- **The 14 tests once proposed for the emulator.** They are now T-A3-69 to -77 and T-B10-49 to
  -53. All pass except T-A3-76 and T-B10-51, as section 10 and m4 section 8 record.
- **m4 section 4, the gaps.**
  - T-B10-13 fails on the keying build; its bench fix is c872817a.
  - T-B10-04 is blocked: TX stays locked until the calibration set is complete.
  - The PA time course and the second-host rows are not in the count.
  - T-B11-04 passes, and T-B5-23 ends in an error, not evidence either way.

  Each of these matches 306.
- No figure from the rerun is claimed.

## Verdict
CLEARED, no findings. The cleared spec head becomes 15c9968b.
