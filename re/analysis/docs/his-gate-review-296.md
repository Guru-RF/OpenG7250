# HIS gate review 296: spec/draft f631d764..46a2cabe

Requested by openg7250 on 2026-12-25. Two pushed commits, product side (the spec), both
editorial:
- a95b5902 makes `ddc0_keyed_max` read the same everywhere after 0152 (i);
- 46a2cabe answers 295 N1 with T-B6-09's window edge.

## Range checks
- f631d764, the cleared spec head, is an ancestor of 46a2cabe. origin/spec/draft is 46a2cabe.
- There are two commits and no merges. Author and committer are on8st on both.
- 4 files changed, 13 lines in and 4 out: network-interface.md, CHANGELOG.md,
  traceability-auto.md and the release-notes draft.
- Saved for the record: .work/clean-room/r296/diff.txt and msgs.txt.

## Clean-room scan
- The diff scan hits only the T-B4-12, T-B6-09 and 0152 traceability rows, for the figures
  already in them.
- The messages have no hits, and there are no hits for "stock", "V1.0.1", "V2.0.1" or
  "factory".

## Content
- **T-B4-12 (a95b5902).** The row now accepts `ddc0_keyed_max` as one of:
  - 0;
  - 48 on the emulator keying and DDC0 build, its value under test (Annex P);
  - 48 on another build, once B4.8's run has passed (0142; 0152 (i)).

  This replaces "the rate the build has shown". It matches the rule of 0152's Applied
  paragraph, and build.sh, which writes `ddc0_keyed_max: 48` only in the emu-keys-ddc0 folder
  (seen in review 294's diff context).
- **Release notes 4.1.** "0 in every build" now excepts the combined build. That matches the
  same rule.
- **Traceability.** 0152's row gains one network-interface reference, which is T-B4-12's new
  citation.
- **T-B6-09 (46a2cabe), 295 N1.** The window's edge is now "as fine as the bench can place the
  answer". A skip in a packet received between a `GET_STATS` request and its answer, or within
  one DDC0 packet period after the answer, counts in either window; every other skip counts in
  the window it falls in.
  - This is what tb's bracket in 76841957 does: it drains before the request and after the
    answer.
  - The row and the test now agree, and the exact rule still holds everywhere else.
  - 295 N1's spec part is closed. tb's part, printing each bracket's width in packets, stays
    with tb.

## Verdict
CLEARED, no findings. 295 N1 is closed for spec, and its tb part (the bracket width in the
output) is still open. The cleared spec head becomes 46a2cabe.
