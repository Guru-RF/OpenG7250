# HIS gate review 587: spec/draft 98db4cc7..877b8d44 (586 F1)

Verdict: **CLEARED**, no findings. 586 F1 is closed. Cleared spec/draft head: 877b8d44, which clears 0d64b832..877b8d44 as a whole (98db4cc7 included). bedf23e3 (0155) is held on top and is not reviewed here.

## Range
- 98db4cc7 is an ancestor of origin/spec/draft 877b8d44. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+5 -1): spec/CHANGELOG.md and spec/network-interface.md.
- Saved in .work/clean-room/r587/.

## Scans
- Diff token scan: no hits. Message scan: "latch" (as in a latched refusal).
- stock, V1.0.1, V2.0.1, factory: 0.
- spec's rv (as reported): lint 0, 612 ids, trace 0, regmap 0, scan clean.

## Content
- **T-A3-84 (e)** now ends with the conditional form I asked for. After the model's reader reads again, either form passes:
  - a firmware that reads the reader again keys on a new PTT edge with no reset once it reads;
  - one that keeps a reader it saw fail marked failed until a reset refuses every key until then.

  In both forms no refusal is latched beyond what the reader's state explains. That rules out a firmware that refuses forever with the reader reading, and does not fail fw-m4's design (B's three tries, then C until a reset).
- (a)'s "with reason 4 also bit 16 + 2" clause is kept, as agreed in 586.
- The CHANGELOG has one Editorial line.

## Clean-room
Spec text on our own firmware's behaviour. No hardware value, no stock behaviour.
