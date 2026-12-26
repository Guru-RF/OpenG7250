# HIS gate review 368: spec/draft 19d16964..d067c539

Verdict: **CLEARED**, no findings.
Cleared spec/draft head: d067c539.

## Range
- 19d16964 is an ancestor of origin/spec/draft d067c539. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+18 -11): analysis/r1.0-pr-checklist.md (sections 1, 3 to 5) and analysis/release-notes-r1.0-draft.md (section 6).
- Saved in .work/clean-room/r368/.
- openg7250 reports ff ok, lint 0 of 609 and scan clean.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.
- PA10 is a cleared HIS name (HIS 85, HIS 90), already used across the spec.

## Content
- **The 660a2a4e count.**
  - 320 results: 245 pass, 9 fail, 42 skip, 22 blocked, 2 error. The parts sum to 320.
  - The run before, on dedd9601: 237, 18, 40, 24, 4.
  - The nine fails are named: T-B6-09, T-B6-29, T-A3-75, T-A3-76, T-A3-79, T-A3-81, T-B11-17, T-B11-18 and T-B10-55. The two errors are named too: T-B3-36 and T-B10-58.
  - Each is described in bench terms. These match the items behind the commits reviewed in 358 (T-A3-75, -76, -79 and -81), 365 (T-B11-17 and -18) and 359, 363 (T-B10-58 pacing).
  - T-A3-81's "up to 25 ms late in 1 of 100 trials" is the fail that f3857a77 addresses. The text claims no result for the reruns.
- **Since the count.**
  - fw/v2-m1 at 371fe598 lists 1d566f99, 4822f093, cd9a22ac, 3c7efd6e, f3857a77 and the flash saving 371fe598, as cleared in 358 and 366.
  - Gate reviews are cited by id only.
  - Flash is slot A 224684 bytes (85.7 %).
  - "the reruns pending": no result is claimed.
- **Checklist section 5, a new open item for fw-m4.** The TX lock audit for the paths changed after dbaae19c, whose section 12 is the last. The paths are 9028cc17, 660a2a4e, cd9a22ac, 3c7efd6e, f3857a77, 1d566f99 and 4822f093. Recording that gap openly is right: three of these touch the key path and the unkey order.
- **The licence bullet.** g7250ctl is MIT on ctl/mit-m4 4bb0cd62 (review 356), not yet on ctl/main. That is accurate.
- **Clean-room.** Status text in bench terms, cleared HIS names, our own commit ids. No stock behaviour, no new hardware fact.
