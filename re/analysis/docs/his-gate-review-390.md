# HIS gate review 390: spec/draft b998af1f..9dbef73d

Verdict: **CLEARED**, no findings. One wording, "gate review 389 pending", is already out of date. spec updates it in its next commit, as openg7250 says.
Cleared spec/draft head: 9dbef73d.

## Range
- b998af1f is an ancestor of origin/spec/draft 9dbef73d. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+18 -9): analysis/r1.0-pr-checklist.md (sections 3 to 5) and analysis/release-notes-r1.0-draft.md (section 6).
- Saved in .work/clean-room/r390/.
- openg7250 reports ff, lint 0 of 609 and scan clean.

## Scans
- Diff token scan: PA10 and the other T/R pin names, cleared HIS names.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
- **The commits since 07d02618** are listed with gate ids only, matching my reviews:
  - ae240c9c (385);
  - 90edbd24 (387);
  - bc0f9e93, 253cc532 (temporary, to be reverted) and 19d23008 as "in review". I have since cleared them in 389, and spec says so in its next commit.
- **emu's reruns on 07d02618** are reported as not counted:
  - T-B11-18 passes its stop and restart, with the stale-edge question closed by 19d16964 and no fw fix needed. That matches my 365 reading that the spec text already covered it.
  - T-B10-55 still fails on the keyed port-1029 gap, with its measurement under way (253cc532).
  - "No result of these is claimed as counted": right.
- **The reopened TX lock audit item and the keying stop** both name the sampler question ("possibly its trace sampler's, only port A hooked without rf.log; a rerun with rf.log settles the image's order"), ae240c9c's test and 90edbd24.
  - The stop "stands until the rerun and the audit's correction are cleared". That matches my (g) as openg7250 and I agreed it.
  - 90edbd24's audit paragraph is part of the correction. The rest is the rerun's result.
- **The stop and reassert item** notes 90edbd24, "open until it is on the image the release builds from". That is right: the fix exists, but no released image carries it yet.
- **Clean-room.** Status text, gate ids, cleared HIS names. No stock behaviour.
