# HIS gate review 478: spec/draft e8b0eaed..eab90671

Verdict: **CLEARED**, no findings.
Cleared spec/draft head: eab90671.

## Range
- e8b0eaed is an ancestor of origin/spec/draft eab90671. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+7 -4): spec/network-interface.md and spec/CHANGELOG.md.
- Saved in .work/clean-room/r478/.
- openg7250 reports ff, lint 0 of 609, trace 0 and scan clean.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.

## Content
- **The rows that restate the mark rule** now carry B11.7's session-end rule (476): a loss after its session's last status packet is counted without the mark. They are Table M-6 `rx_lost`, T-B6-09's marks, T-B10-56's paraphrase, and T-B11-18.
  - Four small insertions, each saying the same as B11.7, with nothing added beyond it.
  - Editorial, and it removes an inconsistency that 476 left.
- **openg7250's sweep for 0153 (a) and 0152 (b1).** A grep for 98.75 in network-interface.md finds only P-RF-3's own "97.75 ms (98.75 ms less `t_step`, 0153)", as at 436, so none is left in live normative text.
- **B6.7's 1 ms** is an informative design target, as openg7250 says. It is not a bound to keep in step with (b1)'s 2 ms status beside a stream.

## Clean-room
Spec text. No stock behaviour.
