# HIS gate review 432: fw/v2-m4 0cec9687..f4eec6f4

Verdict: **HELD** on N1. The code and the test are reviewed, with no findings in them.
The cleared fw/v2-m4 head stays 0cec9687 until fw-m4's comparison of the two app-B images explains the 32 bytes. Not in the j5 set; the set stays at 0cec9687 (429).

## Range
- 0cec9687 (cleared in 426) is an ancestor of origin/fw/v2-m4 f4eec6f4. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- The only file changed is crates/radio/src/ddc.rs (+50). The hunk is at line 3072, inside `#[cfg(test)] mod tests` (from line 1741).
- Saved in .work/clean-room/r432/.

## Full line
Its own log shows 325 "test result: ok" with none failing, 12 ==RUN== and 12 CLIPPY-OK, FULL-LINE-OK at the end, no FAILED, `==COMMIT== f4eec6f4`, and "rgate: ended DONE code 0".

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
- **The new test.** A send held by the chip and then ended by INT_TIMEOUT, with 20 sends refused behind it.
  - The receiver gets packets 0 and 22. rx_lost counts all 21 skipped numbers, and the overrun flag (byte 30 bit 0) is set.
  - Without the TIMEOUT's count it would read 20, which is emu's case for datagram 786 before the emulator's fix.
  - This pins the firmware side of the T-B11-18 overrun item cleared in 431.
- **The comment** calls INT_TIMEOUT "HIS 40's one loss signal of a SEND". That is HIS 40's rule for new firmware: a SEND ended by INT_TIMEOUT counts as lost. It is a rule, not a claim about the chip. "The model now ends it so" is labelled as the emulator's. Fine.

## Note
- **N1. Flash B moved with no product change.**
  - App B reads 224876, down from 224908 at 0cec9687. App A is unchanged at 224876.
  - fw-m4 first said "B's padding moved", then withdrew that (openg7250, 27 Dec), and is now comparing the two B images. A change under cfg(test) should leave the images unchanged, so a 32-byte move in B means something outside the code differs.
  - Not in any keying set. But an image that changes with no product change is not understood, so I hold the clearance until the comparison names the cause. If the cause is outside the code (the embedded revision, or the build path or id), 432 clears. If code or data in B differs, I review that difference.
  - The j5 set is built --repro, and its sums (429) are the reference for keying, not this line's flash.

## Clean-room
Our own firmware's test. No stock behaviour.
