# HIS gate review 580: fw/v2-m4 4ed22ca2..282c4276 (A: the bounded wait's last test)

Verdict: **CLEARED**, no findings. Cleared fw/v2-m4 head: 282c4276.

## Range
- 4ed22ca2 is an ancestor of origin/fw/v2-m4 282c4276. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+88 -11): board/app/src/net.rs, board/app/src/telemetry.rs, crates/radio/src/telemetry.rs and crates/layout/tests/forbidden.rs.
- Saved in .work/clean-room/r580/.

## Scans
- Diff token scan: no hits. Message scan: ADC1, SPI6, EXTI and dma. These are peripheral names already in the product and cleared HIS (HIS 85).
- stock, V1.0.1, V2.0.1, factory: 0.
- **Removed asserts:** poll_deferred_once's count pin, 3 to 4, with poll_bounded's body pinned whole. It is stricter.

## Full line (fw-m4's log for 282c4276)
- ==COMMIT== 282c42762fb7.
- 325 "test result: ok", 0 FAILED, 12 CLIPPY-OK, FULL-LINE-OK twice, 13 ==RUN==.
- rgate: ended DONE code 0.
- Flash: A and B each 224740, unchanged. The padded total is the same, so the function compare is not triggered by size alone. The code change is small and local (wait's loop, poll_bounded's last poll); I re-check it by symbol on the next set, with 565 N3 and 566.

## Content
- **The helper.** g7250_radio::telemetry::bounded_wait loops `if done() { return true } if waited_us() > bound_us { return done() }`. The condition is tested once more after the bound, so a preemption past the bound with the conversion ended meanwhile is a success.
- **Host test:**
  - a 750 us clock jump between a failed test and the time check, with the condition true meanwhile, returns true after exactly two tests;
  - never true gives up after the bound with the last test made;
  - true at once costs no clock read;
  - true only at the last test returns true.
- **Board wait() is the helper** (pinned verbatim), used by the calibration, ready and every conversion wait (three, pinned). Nothing else in telemetry.rs loops on since() but the regulator's start-up delay, which has no condition (pinned by count).
- **CsDevice::poll_bounded** polls once more past its DMA bound instead of returning None (pinned whole). A preempted kept transfer that ended meanwhile is no longer a lost datagram.
- **What this closes and what it does not.** This removes the cause emu saw in f82g: EXTI15_10's load can no longer mark ADC1 failed through the wait alone. The fail-open itself (ADC1 Failed turning every limit off) stays until C. Until then a real conversion failure still leaves the limits inert. B (4474f405) and C follow as their own reviews.

## Clean-room
Our own firmware's wait loops and host tests. No stock behaviour; no hardware value added.
