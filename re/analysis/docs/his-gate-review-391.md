# HIS gate review 391: spec/draft 9dbef73d..14191926

Verdict: **CLEARED**, no findings. No normative text changed. One note (N1) on a count in 0153.
Cleared spec/draft head: 14191926.

## Range
- 9dbef73d is an ancestor of origin/spec/draft 14191926. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+41 -24):
  - decisions/0153;
  - analysis/r1.0-pr-checklist.md and analysis/release-notes-r1.0-draft.md;
  - spec/CHANGELOG.md.
- Saved in .work/clean-room/r391/.
- openg7250 reports ff, lint 0 of 609, trace 0 and scan clean.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none. The removed lines are status prose, replaced.

## Content
- **No normative change.** 0153 stays "proposed, Open (ON8ST)". network-interface.md and the tests are untouched.
- **The cost of (c), measured.** emu's T-A3-76 rerun on 07d02618, store-exact on ports A, C, F and H, not counted.
  - One keyed and one refused example are given with their times.
  - RF gone is judged 0 to about 0.8 ms after `t_rf_off`, within one check's stretch after 07d02618's tick at RF gone.
  - A refused retune misses the 50 ms bound by a fraction of a millisecond.
  - Under (c), 71 of 1001 keyed retunes (about 7 %) are refused; under (a) with `t_step` 1 ms they key. 1 ms covers the 0.8 ms lag plus *s* (tens of µs).
- **The recommendation moves from (c) to (a).** That is consistent with the figures: 7 % refused is more than the "window a host can hardly hit" that (c) assumed. 0153 still leaves the choice to ON8ST, with (c) available if a budget change is unwanted.
  - (a)'s cost is stated: 1 ms of the unmeasured budget (97.75 ms). So is its duty: the lag and *s* become judged firmware timing, as 371 N2.
  - Safety is as reviewed in 372 and 377. (a) delays only a key, after the full sequence.
- **389's three commits** are marked cleared in release notes 6 and checklist 3 and 4, as 390 expected.
- **Clean-room.** Our own timing on our own emulator. No stock behaviour, no hardware fact.

## Note
- **N1. Not all 71 are refusals at the bound.**
  - 0153 says all 71 missed keys are "refused, each by a fraction of a millisecond". emu's own report of the same rerun (relayed 27 Dec) says "71 missed (most dropped ~31 ms, one 'unreleased')".
  - An "unreleased" key is tb's fail class: a release seen with no unkey within 10 ms. It is not a refusal at the bound, and it may be a late unkey, which fw-m4 and tb are looking at.
  - So 0153 should say "70 of 1001 refused at the bound, by a fraction of a millisecond; one under investigation (unreleased)", or give the classes as emu and tb count them.
  - The recommendation does not change. But the decision record should not fold a possible fault into the cost of (c).
