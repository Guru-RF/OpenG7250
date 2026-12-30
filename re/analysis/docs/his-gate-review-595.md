# HIS gate review 595: fw/v2-m4 a73711dc..1bec1b69 (594 F1 and N1)

Verdict: **CLEARED**, no findings. 594 F1 and N1 are closed. Cleared fw/v2-m4 head: 1bec1b69, which clears 3ccf7001..1bec1b69 as a whole (a73711dc included).

## Range
- a73711dc is an ancestor of 1bec1b69. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Saved in .work/clean-room/r595/.

## Scans
- Diff token scan: no hits. Message scan: ADC1 and "latch".
- stock, V1.0.1, V2.0.1, factory: 0.
- **Removed asserts:** needed_inputs' unit assert, rewritten to unjudged_rows. It is stricter: each row's own bit, and none for the other inputs.

## Full line (fw-m4's log for 1bec1b69)
- ==COMMIT== 1bec1b697c8b.
- 325 "test result: ok", 0 FAILED, 12 CLIPPY-OK, FULL-LINE-OK twice, 13 ==RUN==.
- rgate: ended DONE code 0.
- Flash: A and B each 224900, +32. By function: unjudged_rows +112, needed_inputs -72, limits_step -8. That is under the old baseline.

## Content
- **594 F1, closed.** Limits::unjudged_rows(missing) gives the rows in force that cannot be judged:
  - SWR on forward or reflected;
  - the forward row and RF-while-not-keyed on forward;
  - temperature, supply and current on their own input.

  At a stretch's first sample, unjudged trips SENSOR (bit 25, TRIP_COUNT +1) and sets every such row's bit 16 + n, once a stretch. The unkey (reason 4, SENSOR) and the inhibit are as before.
  - Host tests: each row's own bit beside 25 and none for other inputs; with every row in force and ADC1 failed, bits 18, 19, 20, 21, 22, 25 and 26 and no other, with one trip; the key path's test sees 18 with 25.
  - This meets 604f2bc3 and T-A3-84 (a).
- **One trip.** The rows' bits are set without adding to TRIP_COUNT, as my choice "one" on TRIP_COUNT has it. The plausibility fault's own count waits for ON8ST in fw-m4's separate 54339263.
- **594 N1, closed.** forbidden.rs the_sample_missing_mask_is_all_or_nothing_c_n1 pins limits_input_cal as the one setter of Sample::missing, giving only ALL or 0.

## Clean-room
Our own firmware's limits and host tests. No stock behaviour; no hardware value added.
