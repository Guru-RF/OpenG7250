# HIS gate review 540: tb/v1.1 c449c675..94d9194c (a keyer-fed element's RF from cw.log)

Verdict: **CLEARED**, no findings. Cleared tb/v1.1 head: 94d9194c.

## Range
- c449c675 (cleared in 538) is an ancestor of origin/tb/v1.1 94d9194c. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+55 -6): testbench/t_m3_caps.py and unit/test_emu_batch1.py.
- Saved in .work/clean-room/r540/.
- **Units:** I ran the full discover on a detached checkout of 94d9194c, since removed: 2153 tests OK.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content (my (1) of 29 Dec)
- **The source.** T-A3-11's break-in case starts cw.log before its elements and reads it at the end. `element_rf` takes a keyer-fed element's RF on and off from cw.log's marks where offered: a mark-1 entry and the next mark-0 with the same n, in the radio's t_us, with RF off at mark 0. Otherwise it uses the drive words, labelled "drive 0". The source is named in the detail.
- **Stricter.** The unkey-inside-the-element fail now also catches RF off more than 10 ms before the release (`early`), besides an element shorter than 10 ms.
- **No false pass.** "No element in the window" gives no life, and `cap_checks` still needs drive words in each transmission, so an element with no RF still fails.
- **The drive word stays the cap's evidence,** which is right: the cap acts on the drive.
- **Other rows, as tb states:** T-B10-51's CW cases already take cw.log's marks, and T-B10-34 times RF from rf.log, which follows the mark on emu's 79bb00d1. So no emulator row times a keyer-fed key's RF from the drive word.

## Clean-room
Judging code. No stock behaviour.
