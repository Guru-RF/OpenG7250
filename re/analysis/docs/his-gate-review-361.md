# HIS gate review 361: spec/draft 398187bb..20297def

Verdict: **CLEARED**, no findings. 360 N1 is closed.
Cleared spec/draft head: 20297def.

## Range
- 398187bb is an ancestor of origin/spec/draft 20297def. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+4 -2): analysis/radio-day-checklist.md (the T-A3-81 (a) row) and spec/CHANGELOG.md.
- Saved in .work/clean-room/r361/.
- openg7250 reports ff ok, lint 0 of 609, trace 0 and scan clean.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
- **360 N1. Closed.** The row now reads RF off and the last packet on one time base, named in the data file. It gives two examples:
  - a scope with the RF detector at the load and a host output toggled at the last send;
  - or the HackRF and the packet capture on one host clock, with their offset measured once.

  The time base's uncertainty is logged. A trial that comes within that uncertainty of the bound, and so could be late, counts as late. That is the safe direction: an unclear trial becomes a firmware finding, not a pass.
- **Nit, not raised.** The row judges only the upper bound (the latest RF off), as it should. If the lower bound is also read from the same trials, the same rule applies the other way: a trial within the uncertainty of `KEYED_TIMEOUT` counts as early.
- **Safety.** It is unchanged from 360: within the 5 W cap under the bench condition, after step 6.
- **Clean-room.** Measurement method only. No stock behaviour, no hardware fact.
