# HIS gate review 299: spec/draft 00cf93c9..8686ac46 and tb/v1.1 79ce00ac..f9969923

Requested by openg7250 on 2026-12-25. Two parts, both pushed and both on the product side.
- (1) spec 8686ac46 answers 298 N1.
- (2) tb 0b4f143d answers 295 N1, and tb f9969923 answers the 295 catalogue nit.

## (1) spec/draft 00cf93c9..8686ac46
### Range checks
- 00cf93c9, the cleared spec head, is an ancestor of 8686ac46. origin/spec/draft is 8686ac46.
- There is one commit and no merges. Author and committer are on8st.
- 2 files changed, 6 lines in and 3 out: network-interface.md (A3.6) and CHANGELOG.md.
- Saved for the record: .work/clean-room/r299/diff-spec.txt and msgs.txt.

### Scan and content
- The scan hits only PF4 and HIS 85, both cleared. There are no hits for "stock", "V1.0.1",
  "V2.0.1" or "factory".
- **A3.6.** It now reads "PF4 is not named as a candidate ([HIS] HIS 85), its function open
  (the same document, question 1)". That matches HIS 85 and cites the radio question that
  covers it. 298 N1's wording part is closed.
- 298 N1's optional rule part, taking all four lines as SEND, was not taken. That is spec's
  choice, and the gate accepts it.
- **The CHANGELOG.** It gains a dated line. It also changes "PF4 no candidate" to "PF4 not
  named as a candidate" in the same day's 298 entry. That edit is acceptable: it is the same
  day and only a wording change.

### Verdict (1)
CLEARED, no findings. 298 N1 is closed. The cleared spec head becomes 8686ac46.

## (2) tb/v1.1 79ce00ac..f9969923
### Range checks
- 79ce00ac, the cleared tb head, is an ancestor of f9969923. origin/tb/v1.1 is f9969923.
- There are two commits and no merges. Author and committer are on8st on both.
- 8 files changed, 70 lines in and 9 out. product/spec is untouched.
- Saved for the record: .work/clean-room/r299/diff-tb.txt.

### Scan and content
- The scan has no hits in tb's diff, and none for "stock", "V1.0.1", "V2.0.1" or "factory".
- **0b4f143d, 295 N1.** The counted check now prints "the brackets a and b packets wide". The
  widths are the DDC0 packets inside each GET_STATS bracket.
  - It is printed in both places that judge rx_lost: `judge_marks` through `marked_loss`, and
    T-B10-55's window.
  - The units pin the text with 2 and 1 packets wide, and with 0 and 0 for a fake watch that
    has no drain.
  - The judging is unchanged.
  - **295 N1 is closed.**
- **f9969923, the 295 nit.** build.py's `spec_commit` names the newest spec/draft commit whose
  product/spec tree equals the index's (`write-tree --prefix=product/spec/`). If none matches,
  it falls back to the last commit that touched product/spec.
  - The catalogue now reads f631d764. That is right: tb's product/spec equals f631d764, as
    review 295 B checked. Spec's later commits change the tree, so they cannot match.
  - test_catalogue_spec_id covers the match and the fallback without network.
  - **The nit is closed.**
- No assert was removed. openg7250 reports the units OK at 1813 and 1815. I did not rerun
  them.

### Verdict (2)
CLEARED, no findings. 295 N1 and the 295 nit are closed. The cleared tb head becomes f9969923.

## Still open
- **297 N1 (tb).** tb's T-A3-76 judge (8a930a96) still accepts a relay with the same t_us as the
  SEND release as one latch with it. 77b16ffd's text, "in a later write, not the same one",
  makes that a fail. That fix is not in this range.
- **fw-m4's TX lock audit recheck at dbaae19c (295 B).**
