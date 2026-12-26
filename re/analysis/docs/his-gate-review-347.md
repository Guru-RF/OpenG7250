# HIS gate review 347: spec/draft 1996fbc7..124ab598

Verdict: **FINDINGS**, one finding (F1, traceability, in 0152's Applied paragraph) and two notes.
- The normative text (B9.4, Table B4-1 `status_rates`, B10.7, Annex X1 D37, T-B9-01) and the 0006 note are correct, and they are within ON8ST's conditional decision.
- The head is not cleared until F1 is fixed. If F1 is fixed by a cite or a rewording that changes nothing normative, I expect to clear it without further findings.
- The cleared spec/draft head stays 1996fbc7.

## Range
- 1996fbc7 is an ancestor of origin/spec/draft 124ab598. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Nine files changed (+96 -40):
  - spec/network-interface.md;
  - decisions/0152 and decisions/0006;
  - spec/CHANGELOG.md and spec/traceability-auto.md;
  - product-handover.md;
  - analysis/r1.0-pr-checklist.md, analysis/release-notes-r1.0-draft.md and analysis/spec-1.2-version-note-draft.md.
- Saved in .work/clean-room/r347/.
- openg7250 reports ff ok, lint 0 of 609, trace 0, regmap clean and scan clean.

## Scans
- Diff token scan: the hits are HIS-14 and HIS-18 (cleared HIS names, the radio check) and commit ids of earlier gate-cleared ranges.
- Message scan: HIS-14 and HIS-18 only.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Is (b1) within ON8ST's conditional decision?
0152 Decision item 2 says (b1) applies if the measured cut leaves under 10 % margin on the keyed second. It also sets the content of (b1):
- 2 ms while keyed and the owner's DUC I&Q feeds the DUC;
- 1 ms for own CW, the tune carrier or no DUC stream;
- the basis is the emulator count, a floor for the radio;
- HIS-14 and HIS-18 keep their radio check.

The condition is met:
- fw-m4's report (send-0152-margin-2) gives 1021980 µs in a 1025068 µs window. I recomputed it: 0.30 % margin.
- That reading is fw-m4's, relayed. The gate has not seen the count log itself.
- The measurement image of the image set was cleared in review 334.

B9.4, D37, the `status_rates` text, T-B9-01 and the 0006 note carry exactly that content and no more:
- the 2 ms period;
- the 1 ms cases;
- the basis line;
- HIS-14 and HIS-18.

"Beside a DUC stream" points to B2.3 items 1 and 2: the start is the first owner packet while the I&Q feeds the DUC; the end is 25 ms after the last packet, or at once on a disarm or a change of owner. B10.7 defines it the same way, so the rate switch uses the same definition as port 1029's figures. **Within the decision: yes.**

## The tolerance text (B9.4, T-B9-01)
- **Mean.** Any 100 periodic gaps sum to 100 × *T* ± 1 %, so 200 ms ± 2 ms beside a DUC stream. The relative tolerance is unchanged, and immediate sends are still not counted. Correct.
- **Longest gap.** *T* + 1 ms, so 3 ms beside a DUC stream. It keeps 0139's reasoning (the period plus one SPI transfer of about 0.7 ms). Correct.
- **First packet after the key.** It comes within *T* + 1 ms, with *T* the period in force at the key. A key with the stream already running (an unkeyed stream feeds the DUC, B2.3 and T-B5-26) gets 3 ms. A key with the stream starting at or after it gets 2 ms, and the change rule then covers the switch. The text says "and the rules of *T* apply from it". Consistent.
- **A change while keyed.** *T* changes from the first packet after the stream's start or end, and the gap across the change is at most 3 ms.
  - From 1 ms to 2 ms, that is the new *T* + 1 ms.
  - From 2 ms to 1 ms, it allows one gap at the old bound, and the 2 ms bound applies after it.
  - A window spanning the change is not judged for the mean.
  - This is bounded in both directions, with no gap allowed beyond 3 ms.
- **Unkey.** The 50 ms rules apply from the first packet after the unkey, unchanged.
- **T-B9-01.** It carries the same figures: 200 ms ± 1 %, 3 ms gaps, 3 ms to the first packet. It runs both keyed ways and the start and end while keyed, with 3 ms across each change.
- **Other rules timed by status.** I checked the other places in network-interface.md that time anything by status packets. The 200 ms host liveness rule (B5) and T-B9-04 (event registers before or with the next status packet) remain true at 2 ms. Nothing else assumes 1 ms keyed.

## Safety
- D37 says it plainly: SWR and forward power reach the host every 2 ms there, but A3.4's limits act in the radio and are not slowed. No protection rests on the host reading status at 1 ms. I found none in the spec.
- B10.7's sentence keeps "never by cutting the tick" (A3.10).
- 0023, 0025, D1 and D2 are not touched.

## Clean-room
Rates, tolerances and a decision record only. The basis is an emulator count of our own firmware. There is no stock behaviour and no hardware fact beyond the cleared HIS names.

## Finding
- **F1. 0152 Applied states as decided what fw-m4 left to ON8ST.**
  - The Applied paragraph (and CHANGELOG, checklist and release notes in step with it) says three things:
    - "The step-bound firmware item, the long management step while keyed, is fixed under (a) and measured by `gap_1029` on the emulator's rerun";
    - "(b2) goes back to ON8ST only if (b1) and that fix together still leave `gap_1029` rising while keyed";
    - "(b1) alone is expected to leave the margin under 10 %", which is about 5.6 %.
  - fw-m4's own report on this reading (send-0152-margin-2, points 3, 4 and the closing lines) says otherwise:
    - "(b1) is needed but, on this row, not enough by itself";
    - "0152 item 2's 10 % line is not reached with (b1) alone";
    - "(b2) only if both together leave gap_1029 rising. That is ON8ST's choice; spec writes it";
    - it lists "ON8ST's word on point 4's item and on (b1)'s sufficiency" as Waiting, and point 4's item as Blocked until a go.
  - 0152's Recommendation, which ON8ST chose on 2026-12-25, reads "(b2) only if (b1) is not enough", and "enough" there is measured against "the 10 % fw-m4 names".
  - Taking `gap_1029` as the test for (b2) in place of the 10 % line may well be right, since 0152 Decision item 2 says the spec states no margin. But it is a new criterion, and the text attributes it to no one. The paragraph cites only fw-m4's reading.
  - Fix, either way:
    - cite ON8ST's word, with its date, for the step-bound item under (a) and for the `gap_1029` test for (b2); or
    - write both as fw-m4's proposal awaiting ON8ST. For example: "fw-m4 proposes ...; ON8ST's word pending; until it, (b1) alone leaves about 5.6 %, under 0152's 10 %, so whether (b2) comes back is ON8ST's".
  - The normative text needs no change for F1.

## Notes
- **N1. Where the tester puts a stream's end.** The radio places the end 25 ms after the last packet *arrived* (B2.3 item 2), but the test only sees send times on the wire. After the end, the 2 ms bound for *T* = 1 ms is tight. A normal 2 ms-period gap just after the tester's estimated end, but before the radio's, would then fail. Suggestion: T-B9-01 judges the 1 ms rules only from 2 × *T* after the estimated end, or from the first gap under 1.5 ms. The 3 ms gap across the change is unaffected.
- **N2. The 2 ms period is in no record.** `status_rates` keeps 1 ms in its keyed field, and the 2 ms is fixed by B9.4 and D37. A host that times keyed status from the record alone would expect 1 ms beside a DUC stream. D37 covers this. A Host note line in B9.4 ("a host that watches status gaps while keyed beside a DUC stream allows 3 ms") would help. A later record version could carry the period.
