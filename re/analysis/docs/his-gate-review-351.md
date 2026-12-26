# HIS gate review 351: spec/draft 2be6ed0e..89400955

Verdict: **CLEARED**, no findings. 350 N1 is closed.
Cleared spec/draft head: 89400955.

## Range
- 2be6ed0e is an ancestor of origin/spec/draft 89400955. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+6 -2): spec/network-interface.md (B10.5) and spec/CHANGELOG.md.
- Saved in .work/clean-room/r351/.
- openg7250 reports ff ok, lint 0 of 609, trace 0, regmap clean and scan clean.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
- **350 N1. Closed.** B10.5 adds: "a held packet counts once it is read and found to be the owner's High Priority packet, and the unkey, if it is not, still comes by `KEYED_TIMEOUT` + 10 ms".
  - The socket check now only defers the unkey to a read.
  - A foreign packet cannot postpone the unkey.
  - An owner's packet still counts from its arrival, as the earlier sentence of B10.5 says, so both bounds keep the same reference.
- **Editorial.** Still right: the clause states what the bounds, counted from the owner's last packet, already required.
- **Safety.** No bound widens. The upper bound is restated for the foreign-packet case. The stall backstop is untouched.
- **Clean-room.** Our own spec terms. No stock behaviour, no hardware fact.
