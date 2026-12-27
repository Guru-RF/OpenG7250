# HIS gate review 494: tb/v1.1 fc223ec6..5e5179d8 (the A3 key-sequence and RF-path rows on the emulator)

Verdict: **CLEARED**, no findings.
Cleared tb/v1.1 head: 5e5179d8.

## Range
- fc223ec6 (cleared in 493) is an ancestor of origin/tb/v1.1 5e5179d8. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Six files changed (+247 -40).
- Saved in .work/clean-room/r494/.
- **Units:** I ran the full discover on a detached checkout of 5e5179d8, since removed: 2103 tests OK.

## Scans
- Diff token scan: no hits.
- Message scan: "MHz", and PC7, PF6, PH11. The SEND lines, cleared spec terms (A3.6 after Table A3-6b, until P-SYS-8).
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
The A3 key-sequence and RF-path rows also run on the emulator: T-A3-08, -09, -10, -16, -20, -27, -28, -29, -30, -35, -45, -46, -48, -49, -52 and -54. T-A3-25 is left for the ATU rows. The model is unchanged.
- **learn()** takes each tx_band entry's low-pass word unkeyed, with DDC0 in that band (A3.1b; 3.6, 7.1, 14.2 and 21.2 MHz), and tells bands apart by `relay_word`.
  - A shared or unlearned word is a part with `no_pass` (P-RF-1 pending), never a guess.
  - The words are learned from the image at run time. tb holds no relay-bit map, so no RE fact reaches the product side. That is the same as the learned words of T-A3-76 (cleared before).
- **SEND** is read from hw.trace's SEND lines, as T-A3-81 does.
- **A kind the emulator's rf.log lacks,** asked through `at()`, is a part.
  - `unoffered()` names where a check also counts such a kind, and records a part with `no_pass`.
  - So T-A3-10 and -49's "no RF-path event", which counts `rx_att`, cannot pass vacuously on the emulator, where rf.log has no `rx_att`.
- **T-A3-16 and -48** read the supply over-voltage after `sensor_settle`.
- **T-A3-48's `ATU_TUNE`** goes through the uncalibrated guard of 492 (f16be97d): `NOT_CALIBRATED` with no start, the row's own refusal a part.

## Clean-room
Judging code, words learned from the image. No stock behaviour.
