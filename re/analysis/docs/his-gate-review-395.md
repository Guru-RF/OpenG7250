# HIS gate review 395: spec/draft f1f92862..c3c405f0

Verdict: **FINDINGS**: one (F1), a wrong hardware state in the description of the hot-switch fault. One note (N1). The cleared spec/draft head stays f1f92862.

## Range
- f1f92862 is an ancestor of origin/spec/draft c3c405f0. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+20 -14): analysis/r1.0-pr-checklist.md and analysis/release-notes-r1.0-draft.md.
- Saved in .work/clean-room/r395/.
- openg7250 reports ff, lint 0 of 609 and scan clean.

## Scans
- Diff token scan: no hits beyond cleared pin names.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none. The removed lines are status prose, replaced.

## Content
- **The commits since 19d23008** are listed as cleared in 394: 13777f6f, 306f8e5d, cd323efe and c306d78f. bc0f9e93 is marked cleared (389).
- **306f8e5d's fault** is described with the rows emu named and the root it found, the session end's rebuild re-sending the relays' frame. That matches 394.
- **"The counted image 660a2a4e carries that fault; its count's results stand as recorded, … but no image before 306f8e5d keeps the relays still until RF gone at a keyed session end."** That is the right way to say it: the record stands, and its limit is stated.
- **The keying stop is widened:** no image keys a radio until emu's rerun on the cd323efe set shows no chain A change before RF gone, and tb's h5 is in. That matches my h7 and i-checks as openg7250 routed them.
- **The reopened audit item** names 306f8e5d as a path the audit must take. That is right.

## Finding
- **F1. "while SEND and PA10 were still up" has PA10's state the wrong way round.**
  - The text says this once in the release notes and twice in the checklist.
  - emu's i5 (relayed 27 Dec) found the opposite: "only chain A's T/R bit 7 changed, with PA10 low (outputs enabled), so the relay word really moved early; PA10 never rose early".
  - HIS 85: PA10 is chain A's output enable, active low. High means the outputs are disabled.
  - Read as written ("PA10 up", i.e. high), the text says the outputs were disabled, so the early frame could not have reached the relays. That hides the very hazard the fix removes.
  - Fix: "while SEND was still asserted and PA10 low (chain A's outputs enabled), so the relay word moved before RF gone", in all three places.

## Note
- **N1. Wrong commit for 90edbd24's arrival on fw/v2-m1.** The stop and reassert item says 90edbd24's order is "on fw/v2-m1 since 19d23008". fw/v2-m1 moved to 90edbd24 itself after review 387, and to 19d23008 only after 389. Write "since 90edbd24", or name fw/v2-m1's current head.
