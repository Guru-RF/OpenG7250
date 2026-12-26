# HIS gate review 377: spec/draft 5e1bd63d..afcca4a3

Verdict: **CLEARED**, no findings. No normative text changed. One note (N1): the stale commit id, to fix before 0153 is closed.
Cleared spec/draft head: afcca4a3.

## Range
- 5e1bd63d is an ancestor of origin/spec/draft afcca4a3. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+91 -98):
  - decisions/0153 (finished, still proposed);
  - spec/CHANGELOG.md;
  - spec/traceability-auto.md (the row's title).
- Saved in .work/clean-room/r377/.
- openg7250 reports ff, lint 0 of 609, trace 0 and scan clean.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- "Removed asserts": one removed line of 0153's prose. No code.

## No normative change
network-interface.md, the annexes and the tests are untouched. 0153 stays "proposed", with Decision "Open (ON8ST)", and the CHANGELOG and traceability rows say "not applied".

## 0153 as finished
- **The figures** match emu's and fw-m4's as relayed to me on 2026-12-27:
  - the press is read about 0.3 ms after the reason-6 unkey (190 to 2000 µs, median 270);
  - RF gone is judged at the next safety tick, 0 to 2.9 ms after `t_rf_off`, against emu's 30.3 to 32.9 ms from the read;
  - so 304 edges were refused 0 to 2.6 ms past the bound, and 152 keyed where the lag stayed under about 0.3 ms;
  - *s* is 12 to 58 µs.
- **The withdrawals** are named: "5 to 15 ms before the unkey" and tb's first "85 drops".
- **Item 3 read again.** I accept the correction of my 371 reading.
  - Item 3 names an edge right after an unkey as one the wait applies to. It also says that reaching the bound refuses the request.
  - "Covered" means the rule applies; it does not promise a key. So the text is consistent, and an edge refused at the bound is lawful under item 3.
  - What remains is a design choice, not a contradiction. 0153 frames it that way.
- **The options.**
  - (a) `t_step` 1 ms from the later of the edge and the unkey, so 97.75 ms. The lag and *s* would become A3.10 duties, judged as 371 N2 asked.
  - (b) an allowance from the edge, costing every edge its wait and B10.5 the whole allowance.
  - (c) no change, recommended. The firmware keeps its own lag small, and a host that sees no key presses again.
  - The costs are stated right.
- **Safety.** (c) refuses such an edge, which is the safe direction. (a) keys only a genuine waiting edge after the full sequence. Neither touches an unkey.
- **fw-m4's fix** makes the safety tick also due at a pending unkey's RF-gone time. It is cited, but it is local and not yet reviewed. I will review it when it comes. 0153's (c) rests on it, so (c) should not be closed until it is cleared and pushed.
- **Clean-room.** Our own timing, measured on our own emulator and firmware. No stock behaviour, no hardware fact.

## Note
- **N1. The cited fw commit id never reached origin.**
  - 0153 (lines 6, 44, 87 and 107) and the CHANGELOG cite "fw/v2-m1 95df1af4". That is a local id, amended to cbabebd4, and it will never exist on origin, so the citation would dangle.
  - It is not a finding now, because 0153 is proposed, the text marks the commit as local, and nothing normative rests on it.
  - It must be fixed before 0153 is closed. Cite the id as pushed and gate-cleared, which may differ from cbabebd4 if it is amended again. Better still, cite fw commits only once they are on origin.
