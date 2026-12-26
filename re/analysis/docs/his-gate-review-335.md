# HIS gate review 335: spec/draft ad8f2879..d367c6da

Verdict: **CLEARED**, no findings. One nit (N1), not blocking.
Cleared spec/draft head: d367c6da.

## Range
- ad8f2879 is an ancestor of origin/spec/draft d367c6da. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed: product/spec/analysis/r1.0-pr-checklist.md (+9 -7) and release-notes-r1.0-draft.md (+5 -3). Both are analysis files; nothing normative changes.
- Saved in .work/clean-room/r335/.

## Scans
- Diff scan: two hits. Both are the existing cuts sentence (CH394, PA-temperature), repeated on a changed line. These are cleared names in the firmware's own context.
- Message scan: no hits. stock, V1.0.1, V2.0.1, factory: 0.
- openg7250 reports ff ok, lint 0 of 609 and trace 0.

## Content
- **T-B10-51's break-in case.** The checklist (sections 3 and 4) and the release notes (section 6) now say it is fixed in 660a2a4e, citing gate review 333, with B10.5a items 4 and 6. "Judged in the count at 660a2a4e" names where it will be judged. It claims no result, which fits "no other row of it is claimed".
- **The image set.** The 660a2a4e set and its measurement image are stated as gate-cleared (review 334) and in their count for 0152's margin, with no figure yet. No figure is named, which is correct.
- **The estimate label.** fw-m4's about 4.7 % is now described as the static estimate for these cuts, made before they were written: T2 to T6, S3 and S5, with T5 deferred until the count. This matches fw-m4's restated total as openg7250 relayed it (gate 330's follow-up). It replaces the earlier wording, "for the cuts up to 9028cc17", which was wrong. The margin is to be measured on the 660a2a4e count, and the rule that 0152 (b) goes to ON8ST below 10 % is unchanged.
- **Section 5.** fw/v2-m1 is now at 660a2a4e, with 333 and 334 cited by their ids. The release notes' date in section 6 is now 2026-12-26.
- **Clean-room.** The text uses only spec terms (t_settle, the key sequence, B10.5a), commit ids and gate ids. There is no hardware fact, no stock behaviour and no emulator internals. Everything is traceable to cleared reviews 329, 333 and 334.

## Nit
- **N1.** The checklist's Status line still opens "a status list as of 2026-12-25", although it now also cites the 2026-12-26 update to 660a2a4e. Bump the date at the next touch.
