# HIS gate review 593: tb/v1.1 8d7922c2..3675d631 (spec edb77ad1 imported; T-A3-84 (f); 590 N2)

Verdict: **CLEARED**, no findings. 590 N2 is closed. Cleared tb/v1.1 head: 3675d631.

## Range
- 8d7922c2 is an ancestor of origin/tb/v1.1 3675d631. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+97 -22): the spec import, the catalogue, docs/testlist-format.md, t_a3_84.py, unit/test_a3_84.py and product/refmodel (tests/safety.rs and the comments).
- Units: 2252 OK, run by the gate on a detached worktree at 3675d631. The refmodel's 229 cargo tests are tb's report.
- Saved in .work/clean-room/r593/.

## Scans
- Diff token scan: the catalogue's sha256 line only. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- **Removed asserts:** two, each replaced by the same assert with (f) added.
- **The spec import is byte-equal to spec/draft edb77ad1.** I checked network-interface.md, CHANGELOG.md and register-map.yaml by SHA-256, and all three are equal.

## Content
- **T-A3-84 (f)** (case_f, on the unlocked model after (a) to (c) and (e)): keyed, then sensor.set fwd_power_mw null.
  - RF off within 10 ms, from rf.log's rf 0 at or after the fixture's t_us (off_point).
  - fwd_point: reason 4 with id 2, 4 or 10; bits 18, 20 and 26 set; bit 25 clear.
  - Units: each of the three ids passes; bit 26 clear fails, bit 25 set fails, id 5 fails, reason 5 fails; the case order includes (f).
- **The model already acts as (f) needs:** every fed row's bit, and the lowest id, 2. safety::unreadable's comment cites edb77ad1 and names the lowest id as the model's own choice. A new cargo unit covers forward alone.
- **590 N2, closed.** The second reader is labelled "a model construct, not the board's layout (a real second reader would come through the HIS and the gate)" in safety.rs, radio.rs, main.rs, the testlist text and T-A3-84's text.

## Clean-room
Test and reference-model code on our own firmware's behaviour, and spec text imported byte-equal. No stock behaviour.
