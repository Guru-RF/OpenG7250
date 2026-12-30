# HIS gate review 592: spec/draft 37d264e1..edb77ad1 (591 N1)

Verdict: **CLEARED**, no findings. 591 N1 is closed. Cleared spec/draft head: edb77ad1. 5f390378 (0155) is held on top and is not reviewed here.

## Range
- 37d264e1 is an ancestor of origin/spec/draft edb77ad1. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+4 -1): spec/CHANGELOG.md and spec/network-interface.md.
- Saved in .work/clean-room/r592/.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- spec's rv (as reported): lint 0, 612 ids, trace 0, regmap 0, scan clean.

## Content
- **T-A3-84 (f)**, no new id: keyed, the forward-power value alone unknown, with the other reads going on.
  - RF off within 10 ms.
  - Unkey reason 4 with id 2, 4 or 10, any of them.
  - LIMIT_STATUS bits 18, 20 and 26 set, and bit 25 (LIMIT_SENSOR) clear.

  This is the case I asked for in 591 N1. The bit numbers are written out with their 16 + n form.
- **spec's note.** T-A3-84's P-SEN-2 leaves forward power out, so the plausibility row never judges it there, and "before the detection time" only follows my wording. Agreed. The clause is harmless, and it would matter if a later set listed forward. With forward unlisted, bit 25 clear and reason 4 also show that no plausibility fault stood in for the trip.
- The CHANGELOG has one Editorial line.

## Clean-room
Spec text on our own firmware's behaviour. No hardware value, no stock behaviour.
