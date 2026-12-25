# HIS gate review 306: spec/draft 13317576..fc456cd4

Requested by openg7250 on 2026-12-25. One pushed commit on the product side (the spec). It is
analysis text: m3-evidence.md and m4-evidence.md are filled per row from the dedd9601 count.
The source is openg7250's reviewed copy of emu's per-row report, in bench terms.

## Range checks
- 13317576, the cleared spec head, is an ancestor of fc456cd4. origin/spec/draft is fc456cd4.
- There is one commit and no merges. Author and committer are on8st.
- 2 files changed, 129 lines in and 47 out.
- Saved for the record: .work/clean-room/r306/diff.txt and msgs.txt.

## Clean-room scan
- The scan hits only T-A3-61's catalogue title, which names the Table A3-6b pins (PF4, PF6, ...).
  These are cleared HIS 85 names.
- The non-pass reasons are written in bench terms: fixtures, run slower than real time, limits,
  counters. No emulator register, pin map or emulator internals appear.
- The image hashes are cut to 16 hex.
- There are no hits for "stock", "V1.0.1", "V2.0.1" or "factory".

## Content
- **The arithmetic.** The totals add up:
  - 237 + 18 + 40 + 24 + 4 = 323.
  - A2 and A3: 29 pass and 13 rows listed, 42 in all.
  - B5 and B11: 27 pass and 9 rows listed, 36 in all.
  - B10, B9 and T-B6-09: 24 pass, all of them named, and 17 rows listed, 41 in all.
  - The B10 status table: 2 + 20 + 5 + 7 = 34 rows.

  The 14 fails on these pages leave 4 of the 18 to chapters that are not on them. That is
  consistent.
- **The counting rules.** They are stated:
  - a build part replaces the repro result;
  - the timed-bus reruns replace the untimed skips;
  - an id run on two builds takes the worse status;
  - the measurement-build part is not counted.
- **Fails and errors.** Each is "the row as dedd9601 and tb d4883c61 judged it". The "Since"
  column names the later commits, which are all cleared ids: 287 to 303 and 290 to 300. The
  rerun is named as the evidence.
- **T-A3-76's reason.** "The band relays moved in the same step as the key release, before the
  T/R lines were back at receive". This matches 295 B, 297 and 300.
- **Section 7 of m4.** The ek and kd builds are named by build feature and a cut hash. The row
  reads "52 rows, 31 pass". I cannot recount that against the source, which is not on a branch.

## Notes
- **N1 (openg7250 and fw-m4: an open image result).** T-B6-09 failed on dd and kd: "96 ksps
  beside the owner's DUC stream: no packets in the 2 s window (the image stopped streaming)".
  The page says so itself: "that the image stopped streaming has no fix named". None of the
  later fixes covers it:
  - dbaae19c is tests only;
  - c872817a and 76841957 are bench changes.

  It should be tracked as an image question before the rerun, or the rerun should show it gone.
  It is not a finding on the spec text, which records it faithfully.
- **N2 (spec, traceability).** The per-row source is "emu's per-row report ... read and copied
  by the openg7250 session; not from a branch", over "14 run ids". The text names neither the
  ids nor where the copy is kept. A list of the 14 run ids, or the path of the kept copy (emu's
  .private or the coordinator's .work), would let the rows be traced back. That is the
  durable-evidence rule.

## Verdict
CLEARED, no findings. The cleared spec head becomes fc456cd4. N1 goes to openg7250 and fw-m4,
and N2 to spec.
