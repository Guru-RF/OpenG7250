# HIS gate review 492: tb/v1.1 9fef2f99..3ce9f9e6

Verdict: **CLEARED**, no findings.
Cleared tb/v1.1 head: 3ce9f9e6.

## Range
- 9fef2f99 (cleared in 491) is an ancestor of origin/tb/v1.1 3ce9f9e6. Two commits (82cba8ad, 3ce9f9e6), no merges.
- Author and committer are on8st <258096273+on8st@users.noreply.github.com> on both.
- Saved in .work/clean-room/r492/.
- **Units:** I ran the full discover on a detached checkout of 3ce9f9e6, since removed: 2095 tests OK.

## Scans
- Diff token scan: no hits. Message scan: "HIS-08".
- stock, V1.0.1, V2.0.1, factory: 0. The scan shows only the catalogue hash.
- Removed asserts: none.

## Content
- **3ce9f9e6.** tb's product/spec tree is 05a32587, identical to spec/draft f16be97d's (cleared in 489).
- **82cba8ad.** T-A3-17, T-B10-22 and T-B8-16 also run on the emulator, under f16be97d.
  - Where ATU_STATE reads 5 (no P-ATU-1, HIS-08), `ATU_TUNE = 1` is checked as refused with `NOT_CALIBRATED`, and no start (ATU_STATE still 5, unkeyed after 0.3 s). Any other answer fails.
  - The row's own refusal is then a part with `no_pass`, naming why, on the emulator and the radio alike.
  - Elsewhere (the model, or a build with P-ATU-1), the rows run as before.
  - That is what 489 cleared: the start is refused either way, and the row's own refusal is claimed only where P-ATU-1 is held. A wrong answer, or a start, fails.
- **T-B8-16's inhibit case on the emulator:** a raw word 5 °C above T3 is held until LIMIT_INHIBIT bit 3 sets, then cleared, so the 0 W band case is not refused because of the inhibit. That separates the two causes, as the row needs.

## Clean-room
Judging code and the spec import. No stock behaviour.
