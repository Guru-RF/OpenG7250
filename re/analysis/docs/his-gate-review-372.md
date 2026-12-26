# HIS gate review 372: spec/draft 73063464..24f0cb80

Verdict: **CLEARED**, no findings. 371 N1 and N2 are taken into 0153. No normative text changed. One note (N1) for ON8ST's choice.
Cleared spec/draft head: 24f0cb80.

## Range
- 73063464 is an ancestor of origin/spec/draft 24f0cb80. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+111 -71):
  - decisions/0153 (reworked, still proposed);
  - analysis/r1.0-pr-checklist.md (section 5);
  - spec/CHANGELOG.md;
  - spec/traceability-auto.md (the row's title).
- Saved in .work/clean-room/r372/.
- openg7250 reports ff, lint 0 of 609, trace 0 and scan clean.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- "Removed asserts": one removed line of 0153's own prose. No code.

## No normative change
network-interface.md, the annexes and the tests are untouched. 0153 stays "proposed, Open (ON8ST)", and the traceability row says "not applied". Checklist section 5's TX lock audit item is marked Done at fw 40b6f87d, citing review 369 by id. That matches 369.

## 0153 as reworked
- **371 N1. Taken in.** *s* is now measured: emu over 697 unkeys, from RF gone to the first chain A byte, min 12 µs, median 34 µs, max 58 µs; the 111 late cycles show the same. The 5 ms is named as 358 N2's assumption and withdrawn.
- **The real cause is now stated.** On a keyed retune, the host's new edge arrives 5 to 15 ms before the image's unkey (reason 6, A3.4 "TX frequency"). So RF gone plus `t_settle` ends 55 to 65 ms after the edge, past the 50 ms bound from the edge. That is a case item 3 does not name: an edge that waits for an unkey still to come.
- **(a)** counts the wait from the later of the edge and the unkey. The bound is `t_rf_off` + `t_step` + `t_settle`, with `t_step` = 1 ms.
  - The arithmetic holds: 98.75 − 1 = 97.75 ms.
  - 1 ms covers the measured *s* with margin for the radio.
  - **371 N2. Taken in:** *s* ≤ `t_step` becomes a firmware duty under A3.10, judged by T-A3-76 on the emulator (the latest of every unkey) and by the radio-day row (358 N2, 360 N1), with *s* added there.
  - The time from the edge to the unkey falls under the unkey's own rules: port 1027's read bound, plus a figure the spec would state for the unkey's step.
  - B10.5's underrun lower bound is not widened for an edge that arrives while keyed. The reasoning is given (the host is already streaming, and the FIFO is emptied at the unkey), and the point is marked as part of ON8ST's choice.
- **(b)** a fixed allowance from the edge, at least 15 ms, so 83.75 ms. Right as stated: the time from the edge to the unkey is no fixed figure.
- **(c)** refuse, which is today's image. Right as stated: a keyed retune needs a second press.
- **Safety.**
  - No option changes the unkey or its timing.
  - (a) keys on a genuine 0→1 edge after the full RF-path change and `t_settle`. Item 3's existing refusals still apply during the wait: a further TX RF-path change, the bound, and another source's edge.
  - A3.4's rule that keying again needs a new 0→1 request is kept, because the waiting edge is that request.
  - A3.4 limits, the keyed timeout and the backstop are untouched.
- **Outside this decision, recorded.** emu's per-edge figures: 304 of the keyed-retune edges got the reason-6 unkey 0.3 ms after the edge and no new key. fw-m4 is placing that refusal. It is a separate item, and I will review it when it comes.
- **Clean-room.** Our own timing, measured on our own emulator and firmware. No stock behaviour, no hardware fact.

## Note
- **N1. Measure the unkey's own step too before stating its figure.**
  - (a) makes the spec state a figure for the unkey's step to RF off, "for example 5 ms after the packet is read". The same lesson as 371 N1 applies.
  - The edge-to-unkey time measured so far (5 to 15 ms) includes port 1027's read wait, up to 10 ms beside a DUC stream. So the step after the read is not yet known on its own.
  - emu can give the time from the packet's read to RF off over the same run. The figure should then be chosen to cover it, with margin for the radio.
