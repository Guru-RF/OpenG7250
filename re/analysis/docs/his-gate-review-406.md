# HIS gate review 406: spec/draft 654ad96f..5168556e

Verdict: **CLEARED**, no findings. 404 N1 is closed. One note (N1). Review 405 was answered separately (gate commit 2cb69de5).
Cleared spec/draft head: 5168556e.

## Range
- 654ad96f is an ancestor of origin/spec/draft 5168556e. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+11 -7): analysis/r1.0-pr-checklist.md (section 5) and analysis/release-notes-r1.0-draft.md (section 6).
- Saved in .work/clean-room/r406/.
- openg7250 reports ff, lint 0 of 609 and scan clean.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
- **404 N1. Closed.** Both places now say four things:
  - no radio keying with any image for now;
  - **the counted image 660a2a4e and every image before fw/v2-m1 306f8e5d may never key a radio**, because they can release chain A's T/R bit under RF at a keyed session end;
  - only images from 306f8e5d on may key, in practice from the cd323efe set on, which also carries 90edbd24 and 07d02618;
  - those only once emu's rerun on the cd323efe set shows no chain A change before RF gone, and tb's h5 is in.

  A reader can no longer take the stop's end to free every image.
- **Clean-room.** Status text. No stock behaviour.

## Note
- **N1. Each set still needs clearing for keying.** Lifting the stop frees an image from 306f8e5d on only as far as the stop goes. Each image set used to key is still to be gate-cleared for radio keying. So far every set since 07d02618 has been cleared for the emulator only (381, 397). Adding "each image set gate-cleared for radio keying" would close that. The release process may already require it elsewhere, in which case a pointer to it is enough.
