# HIS gate review 185

- Range: tb/v1.1 2862d55b..0595776c (one commit, no merges). 2862d55b is an ancestor of 0595776c.
- Cleared HIS base: his/next 40d38eb1.
- Verdict: **CLEARED, no findings.** Cleared tb head 0595776c.

## The commit

0595776c checks and corrects T-B10-58's emulator drain before the low interval. In emu's job on 3683aa56 with tb 48b18d20, the drain overshot: the judged interval read 0 to 576 samples.

- A new `hold_low` step runs after `drain_emu`. It watches the status packets' DUC depth (bytes 35–36, B9.2, 0004, as in review 177) for 50 ms.
- It then either tops the FIFO up or drains it again:
  - to top up, it stops duc.feed, the host sends the missing packets on the next sequence numbers, and duc.feed restarts after them;
  - to drain, it repeats the drain.
- It makes at most 4 tries, until no depth reads 0, the mean is at least 1.5 ms and every depth is under 960 samples.
- The judging is unchanged.
- Units are included.

This is bench code only, on the cleared duc.feed and the status packet's spec fields. No pin, register, clock or format reaches the product side.

## Scans

- The token scan of `git diff 2862d55b 0595776c`: no hits.
- The commit-message scan: no hits.
- No stock-firmware content and no local paths.

## Safety (0023, 0025)

This is test code on the emulator, and no limit or keying path changes.
