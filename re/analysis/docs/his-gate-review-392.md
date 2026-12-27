# HIS gate review 392: spec/draft 14191926..f1f92862

Verdict: **CLEARED**, no findings. 391 N1 is closed.
Cleared spec/draft head: f1f92862.

## Range
- 14191926 is an ancestor of origin/spec/draft f1f92862. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+9 -5): decisions/0153 and spec/CHANGELOG.md.
- Saved in .work/clean-room/r392/.
- openg7250 reports ff, lint 0 of 609, trace 0 and scan clean.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
- **391 N1. Closed.**
  - 0153 now reads "70 of 1001 keyed retunes refused at the bound by a fraction of a millisecond, plus one bench pairing artefact".
  - The artefact is named: key 9, where release and press entered the socket in the same microsecond. The image unkeyed correctly, with drive 0 at 173 µs after the release, and tb names it a part.
  - The same correction is made in (a)'s For, in (c)'s Against and in the CHANGELOG line.
  - git grep finds no remaining "71" count in 0153 or the CHANGELOG.
  - That matches tb's and emu's finding as openg7250 relayed it. A release seen with an unkey 173 µs later is well within 10 ms, so the "unreleased" label was the pairing, not the image.
- **No normative change.** 0153 stays proposed, recommending (a).
- **Clean-room.** Counts on our own emulator. No stock behaviour.
