# HIS gate review 584: fw/v2-m4 282c4276..3ccf7001 (B: a transient conversion does not latch)

Verdict: **CLEARED**, no findings. Cleared fw/v2-m4 head: 3ccf7001.

## Range
- 282c4276 is an ancestor of origin/fw/v2-m4 3ccf7001. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+57 -2): board/app/src/telemetry.rs, crates/radio/src/telemetry.rs and crates/layout/tests/forbidden.rs.
- Saved in .work/clean-room/r584/.

## Scans
- Diff token scan: no hits. Message scan: ADC1, ADC and "latch": peripheral names already in the product and HIS 85.
- stock, V1.0.1, V2.0.1, factory: 0. **Removed asserts:** none.

## Full line (fw-m4's log for 3ccf7001)
- ==COMMIT== 3ccf70010d04.
- 325 "test result: ok", 0 FAILED, 12 CLIPPY-OK, FULL-LINE-OK twice, 13 ==RUN==.
- rgate: ended DONE code 0.
- Flash: A and B each 224708, -32 by padding. Margins 360 and 392. This code change goes into the symbol re-check on the next set, with 565 N3, 566 and 580.

## Content
- **convert() retries.** It is `first_of(CONVERSION_TRIES, || convert_once(c))`, pinned verbatim, with CONVERSION_TRIES = 3.
- **convert_once.** It waits at most CONVERSION_US for EOC. On a timeout it sets ADSTP and waits at most CONVERSION_US for ADSTART to clear, so the next try starts afresh (pinned). The stop's behaviour is cited to RM0468 ADC_CR, a public reference-manual fact.
- **The latch.** Only three failures in a row give None, and only then does convert_all mark ADC1 Failed. A host test on first_of covers 0 to 4 failures: the word is kept after 0 to 2, it is never tried past three, and the first success makes no further try.
- **Worst case.** Every try failing costs 3 × (200 + 200 us), 1.2 ms of one tick, once: the reading then stops. That figure goes into fw-m4's net-task list (my add (5) on B).
- The stop wait's result is ignored. That is right: if ADSTP did not complete, the next try fails too, and three failures mark the reader failed, which C must then make fail-closed.
- **Since A (580), a preempted conversion already succeeds.** B now covers real converter faults that clear on a restart. The fail-open itself stays until C (df0da5d2).

## Clean-room
Our own firmware's ADC handling and host tests. The ADSTP behaviour is from ST's public reference manual RM0468, a hardware fact. No stock behaviour.
