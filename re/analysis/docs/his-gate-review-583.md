# HIS gate review 583: spec/draft c40467b8..0d64b832 (582 F1)

Verdict: **CLEARED**, no findings. 582 F1 is closed. Cleared spec/draft head: 0d64b832, which clears da0fbfa2..0d64b832 as a whole (c40467b8 included). db38c6f6 (0155) is held on top and is not reviewed here.

## Range
- c40467b8 is an ancestor of origin/spec/draft 0d64b832. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+6 -2): spec/CHANGELOG.md and spec/network-interface.md.
- Saved in .work/clean-room/r583/.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- spec's rv (as reported): lint 0, 612 ids, trace 0, regmap 0, scan clean.

## Content
- **T-A3-85 (a)** now reads "RF off ... within 10 ms of the hold, flat (a bound the firmware sets for itself, or P-SEN-2's detection time, does not widen it; informative: on fw-m4's design ... about 1.2 ms with three tries; gate review 582 F1)".
- The "within that time + 10 ms" alternative is gone: the diff removes it and adds it nowhere.
- The CHANGELOG has one Editorial line, and T-A3-85's own line cites 582.
- That is the choice I made in 582 F1, with the firmware figure kept informative only.

## Clean-room
Spec text on our own firmware's behaviour. No hardware value, no stock behaviour.
