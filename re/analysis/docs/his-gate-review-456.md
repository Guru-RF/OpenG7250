# HIS gate review 456: spec/draft d4f8c940..9308a1ad

openg7250 numbered this "455".

Verdict: **CLEARED**, no findings.
Cleared spec/draft head: 9308a1ad.

## Range
- d4f8c940 is an ancestor of origin/spec/draft 9308a1ad. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+10 -1): spec/network-interface.md (B10.5a "First element of a transmission") and spec/CHANGELOG.md.
- Saved in .work/clean-room/r456/.
- openg7250 reports ff, lint 0 of 609, trace 0 and scan clean. The rv "removed asserts" hit is the spec word "asserted" in prose; I checked it.

## Scans
- Diff token scan: no hits. Message scan: "latch", the spec's own term.
- stock, V1.0.1, V2.0.1, factory: 0.

## Content
B10.5a now says: where the key needs an RF-path change, the one settle of A3.9a items 2, 3 and 3a (the band relays and the key sequence's T/R relay commanded together, `t_settle` from the last command) is item 3's wait for that edge. Key-on comes when it ends, a paddle released before then forms no element and nothing is latched, and only an element still held then is sent whole through the rest of the sequence (SEND, the RF delay).
- **It matches T-B10-51's second case and A3.1a**, and the placement and fix of 453.
- "Released before then" covers a release while RF is still going (0153's wait from the later of edge and unkey) as well as one during the settle. So no gap opens before the relays are commanded.
- After the settle, the press is inside item 4's sequence, where 6775dca2's whole-first-element rule applies. The text keeps that.
- **A clarification, not a relaxation.** It states the rule the image broke. The fix (fw-m4) and T-B10-51 judge it.

## Clean-room
Spec text. No stock behaviour.
