# HIS gate review 512: spec/draft 3260ebce..aefb635e (decision 0154 (a), A3.10's masked sections)

Verdict: **CLEARED**, no findings.
Cleared spec/draft head: aefb635e.

## Range
- 3260ebce (cleared in 509) is an ancestor of origin/spec/draft aefb635e. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+100 -3): network-interface.md (A3.10, header), decisions/0154-masked-sections-and-the-watchdog-bound.md (new), CHANGELOG.md and traceability-auto.md.
- Saved in .work/clean-room/r512/.
- openg7250 reports ff, lint 0 of 609, trace 0 and scan clean.

## Scans
- Diff token scan: no hits. Message scan: "HIS-13", the cleared HIS section.
- stock, V1.0.1, V2.0.1, factory: 0.

## A3.10, checked against what I asked in 483 N1 and noted for this review
- **The bound.** Outside flash work, each masked section MUST be shorter than one sample-ready period at the rate in force (20.8 µs at 192 ksps), and no SPI transfer runs masked.
  - Against fw-m4's longest, the time driver's queue walk at 5 to 10 µs, it holds.
  - It stays far inside Table A3-2's 10 ms and A3.6's 20 ms.
- **No unbounded loop and no wait on a peripheral** in a masked section, so its length is known at build. That is 483 N1's point.
- **The backstop named.** A hang inside a masked section is ended only by the independent watchdog, "not by the backstop, whose timer is an interrupt and cannot act while interrupts are masked". A3.6 "Stall while keyed" bounds a stall with interrupts enabled.
- **The watchdog's bound:** 64000 LSI periods, 2 s nominal, 2.177 s at 29.4 kHz.
  - The facts are cited to `[HIS] HIS-13, his/next ca9bb856` (cleared in 486): the LSI 29.4 to 33.6 kHz over the temperature and supply range, nothing on the board trims it, and it cannot be stopped once running.
  - The refresh (the thread-mode task every 250 ms after the safe-state check; the flash routines while masked, never keyed) is fw-m4's firmware fact.
  - It is stated as the last resort, "far over every keyed bound".
- **Flash work** may stay masked for the erase or program, since it runs only after the arm is dropped and RF is gone, with the pins at their A3.6 levels (B2.3, 0055 point 3). That matches A3.6b's exception.

## Decision record 0154
Context, options (a) to (c), Decision (a) as ON8ST accepted on 28 Dec, Consequences, and Sources (A3.6, A3.10, B2.3, 0055, 0147, HIS-13, gate review 483 N1). Traceability holds.

The decision lists outside the spec (handover, design note, 1.2 note, checklist, release notes) follow in 514.

## Clean-room
Spec text with cleared HIS facts and our own firmware's figures. No stock behaviour.
