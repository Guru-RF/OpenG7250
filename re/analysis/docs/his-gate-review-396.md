# HIS gate review 396: spec/draft c3c405f0..3ef8d84a (with 395)

Verdict: **CLEARED**, no findings. 395 F1 and N1 are closed. With 396, the range f1f92862..3ef8d84a is cleared.
Cleared spec/draft head: 3ef8d84a.

## Range
- c3c405f0 is an ancestor of origin/spec/draft 3ef8d84a. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+5 -5): analysis/r1.0-pr-checklist.md and analysis/release-notes-r1.0-draft.md.
- Saved in .work/clean-room/r396/.
- openg7250 reports ff, lint 0 of 609 and scan clean.

## Scans
- Diff token scan: PA10, a cleared HIS name.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none. The removed lines are the old prose.

## Content
- **395 F1. Closed.** All three places now read "while SEND was still asserted and PA10 low (chain A's outputs enabled), so the relay word moved before RF gone": twice in the checklist, once in the release notes.
  - That matches emu's i5 and HIS 85 (PA10 is chain A's output enable, active low).
  - git grep on spec/draft finds no "PA10 were still up" left.
- **395 N1. Closed.** 90edbd24 reads "on fw/v2-m1 since 90edbd24 (now at cd323efe)" in the checklist's stop and reassert item and in the release notes' keying-stop bullet. No "since 19d23008" is left.
- **The rest of 395's content** stands as reviewed there: the commits since 19d23008, 306f8e5d's fault and root, the counted image 660a2a4e named as carrying it with its results standing, the widened keying stop, and the audit item naming 306f8e5d.
- **Clean-room.** Status text, cleared HIS names. No stock behaviour.
