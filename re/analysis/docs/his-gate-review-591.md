# HIS gate review 591: spec/draft 877b8d44..37d264e1 (590 N1)

Verdict: **CLEARED**, no findings, one note. 590 N1 is closed on spec's side. Cleared spec/draft head: 37d264e1. 08f1004f (0155) is held on top and is not reviewed here.

## Range
- 877b8d44 is an ancestor of origin/spec/draft 37d264e1. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+9 -2): spec/CHANGELOG.md and spec/network-interface.md.
- Saved in .work/clean-room/r591/.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- spec's rv (as reported): lint 0, 612 ids, trace 0, regmap 0, scan clean.

## Content
- **The paragraph above Table A3-2** now reads: a single sensor's value unknown for another reason unkeys with the limit id of any one of the rows that sensor feeds, with LIMIT_STATUS bit 16 + n set for every row it feeds.
  - The example: forward power feeds 2 LIMIT_SWR, 4 LIMIT_FWD_POWER and 10 LIMIT_RF_NOT_KEYED, and the reference model takes the lowest.
  - "That row's own limit id" is gone (no added line keeps it).
- **The row mapping** follows Table A3-2's own input column: SWR from forward and reflected, forward power from forward, RF while not keyed from forward.
- **This is the second form I offered in 590 N1, and I keep it rather than pinning "the lowest".** Every fed row's bit is required, so the trip is fully visible whichever id the unkey carries. A firmware is not failed on the model's own choice.
- T-A3-84 (c) is unchanged: supply feeds row 5 only. The CHANGELOG has one Editorial line.

## N1: no case yet for a sensor that feeds several rows
- T-A3-84 (c) tests supply, which feeds a single row. The new "any one id, every fed row's bit" rule has no case of its own.
- A case on the reference model would cover it, either T-A3-84 (c) widened or an (f) with no new id: keyed, forward power alone unknown (the other reads going on), before P-SEN-2's detection time; unkey reason 4 with id 2, 4 or 10; LIMIT_STATUS bits 18, 20 and 26 set; bit 25 clear.
- For spec's next commit, and tb's model rows after it. Not blocking.

## Clean-room
Spec text on our own firmware's behaviour. No hardware value, no stock behaviour.
