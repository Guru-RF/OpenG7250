# HIS gate review 384: spec/draft 11402423..b998af1f

Verdict: **CLEARED**, no findings. 383 N1's tracking is in place.
Cleared spec/draft head: b998af1f.

## Range
- 11402423 is an ancestor of origin/spec/draft b998af1f. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+4): analysis/r1.0-pr-checklist.md (section 5).
- Saved in .work/clean-room/r384/.
- openg7250 reports ff, lint 0 of 609 and scan clean.

## Scans
- Diff token scan: PA10, PF6, PC7 and PH11, all cleared HIS names. Message scan: PA10.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
- **The open item** sits after the reopened TX lock audit item. It names the rule (A3.6 after Table A3-6b, spec 11402423: the three T/R lines before PA10, in a later write) for both the unexpected stop and a found-out reassert. It states that fw/v2-m1 07d02618 does not meet it, because stop.rs applies RESET_PLAN, which writes PA10's port before ports F and C.
- **Matches what I checked in 383.** In RESET_PLAN, port H also comes after port A, so PH11 is late as well. "PA10's port before ports F and C" understates it slightly, but the item's rule names all three lines, so nothing is lost.
- **The reassert path.** I checked only the stop path in 383. The reassert is listed on fw-m4's own account (its point 4). I will check both paths when the fix comes.
- **Clean-room.** Status text, cleared HIS names. No stock behaviour.
