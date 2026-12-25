# HIS gate review 321: spec/draft e6afe123..26bc4f2c

Requested by openg7250 on 2026-12-25. One pushed commit on the product side (the spec):
- checklist section 4's reference-model item is marked done;
- tb's answers on T-A3-13, -16, -25 and -56 are entered in m3-evidence sections 2, 3, 8 and 10.

## Range checks
- e6afe123, the cleared spec head, is an ancestor of 26bc4f2c. origin/spec/draft is 26bc4f2c.
- There is one commit and no merges. Author and committer are on8st.
- 2 files changed, 23 lines in and 17 out: m3-evidence.md and r1.0-pr-checklist.md.
- Saved for the record: .work/clean-room/r321/diff.txt and msgs.txt.

## Clean-room scan
The diff and messages have no hits, and there are no hits for "stock", "V1.0.1", "V2.0.1" or
"factory". The reasons are given in bench terms and decision numbers: the flood rate, 0084 and
0103.

## Content
- **T-A3-13.** It is a part unlocked. The one part is the flood at line rate, which depends on
  load: 629 Mbit/s reached unlocked, while the settle variant reached 1096 Mbit/s and passed,
  and 70476ff 1189. Every other check ran and passed.
- **T-A3-16.** It is a part, by 0084: the condition cannot clear under a held PTT. It is listed
  as not shown on the model (0092 item 3) unless a pass comes.
- **T-A3-25.** It is a part, by 0103: no retune inside one tx_band entry. The retune to another
  entry is judged, and it unkeys with reason 6. It is listed as not shown on the model unless a
  pass comes.
- **T-A3-56.** It passes whole on the settle variant, where the bound part is judged. It stays a
  part unlocked.
- Each of these matches the 319 rows file: unlocked skip, and S pass or skip as stated.
  Section 8's list gains T-A3-13, -16 and -25 as new parts.

## Finding
**F1 (status, accuracy).** Checklist section 4 is marked "**Done** ... Every in-scope test passes
on the reference model, or is a part or skip named in the evidence with its reason". But tb has
since found a defect in its own catalogue, as openg7250 relayed after this push:
- two bodies are registered for T-B8-16. The later one (t_proposed, for 0084) shadows the older
  one (t_radio_bodies) and drops its in-fault NOT_ARMED case;
- T-B10-12 has a second duplicate.

So the recount's results for those ids come from the wrong body. T-B8-16's skip has no valid
reason yet, and T-B10-12's result is in doubt.
- **Fix:** leave the item open, or mark it done with T-B8-16 and T-B10-12 named as open until
  tb's duplicate-id fix and their recount.

The spec text was written before tb's finding, so this is no fault of spec's reading, but the
checklist must not show done over a known bench defect.

## Verdict
FINDINGS: F1, no clean-room leak. The cleared spec head stays e6afe123 until F1 is fixed. The
m3-evidence changes are otherwise cleared.
