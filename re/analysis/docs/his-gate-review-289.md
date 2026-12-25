# HIS gate review 289: spec/draft 86d2685a..7a312051

Requested by openg7250 on 2026-12-25. One editorial commit, pushed, product side (the spec), and
LICENSES.md:
- T-B6-09's unkeyed run beside the owner's DUC stream is split into two sub-runs: TX not armed,
  and TX armed and unkeyed;
- review 288's N1: the two `re/analysis/` rows now name `re/analysis/LICENSE` as their notice.

## Range checks
- 86d2685a (the cleared spec head, review 288) is an ancestor of 7a312051. The range has one
  commit and no merges. origin/spec/draft is 7a312051. Author and committer are on8st.
- 3 files changed, 8 lines in and 3 out: LICENSES.md, CHANGELOG.md and network-interface.md
  (row T-B6-09).
- Saved for the record: .work/clean-room/r289/diff.txt, msgs.txt and ni-base.md
  (network-interface.md at 86d2685a).

## The row against the spec
- The not-armed sub-run, where port 1029 may be read only to the CH394's header, is B10.7 "DDC0
  beside a DUC stream" item 3, already in the base text.
- The armed sub-run, where port 1029 is read in full from the arm on, is the same item's next
  sentence ("from the arm on it reads the samples in full"). "DDC0 still has the bus first" is
  item 2, unkeyed.
- Each rate of the armed sub-run is set before the arm, so that no set-up is held while armed
  and reason 16 does not occur (0144, Table B8-3). The row only avoids a case that another test
  judges. It weakens no check.
- "48 and 96 ksps without loss" in the armed sub-run fits item 2: DDC0 has the bus first, and
  the DUC's losses show in `gap_1029` while unkeyed, not as DDC0 losses. The 192 ksps marks and
  the 18 % share are unchanged.
- The rest of the row (the marks, the radio bound waiting for HIS 90 F4-Q1, the keyed part) is
  unchanged.

## Against review 288 N1
Closed. Both `re/analysis/` rows now give `re/analysis/LICENSE` (e5d06780) as their notice. The
holders are unchanged.

## Clean room
- No new HIS fact. The row restates B10.7 items 2 and 3 and 0144.
- No stock behaviour is described.
- **Token scan:** row T-B6-09, from the CH394 and the 64 MHz core already in it. Nothing new.
- **Commit-message scan:** no hits.
- **Stock words:** none in the diff or the message.
- **Safety under 0023 and 0025:** unchanged. The test adds a run and loosens nothing.

## Findings
None.

## Verdict
CLEARED, no findings. Review 288 N1 is closed. The cleared spec head is 7a312051.
