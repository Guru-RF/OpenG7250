# HIS gate review 578: spec/draft 604f2bc3..2205d4bd (577 N1)

Verdict: **CLEARED**, no findings. 577 N1 is closed. Cleared spec/draft head: 2205d4bd. b5d5525d (0155) is held on top and is not reviewed here.

## Range
- 604f2bc3 is an ancestor of origin/spec/draft 2205d4bd. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+4 -1): spec/CHANGELOG.md and spec/network-interface.md.
- Saved in .work/clean-room/r578/.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- spec's rv (as reported): lint 0, 611 ids, trace 0, regmap 0, scan clean.

## Content
- **T-A3-84 (a)** now requires all of these whichever unkeys first:
  - RF off within 10 ms;
  - reason 4 with limit id 9;
  - the LIMIT_STATUS bits (16 + 9, 16 + 2 and each other served row).

  The two candidates are this rule's trip and the plausibility row's SENSOR_IMPLAUSIBLE for the sensors P-SEN-2 still lists on that reader (PA temperature, supply, current), which may enter in the same tick.
- The fault state itself stays with T-A3-65 and T-A3-66.
- The CHANGELOG has one Editorial line.
- **What this means for the firmware.** In the tick where both act, TX_STATE must show the trip's reason 4 with id 9, not the fault's unkey reason. So the firmware records the trip's unkey before entering the fault, in that tick. fw-m4's C does this: Limits::step unkeys with SENSOR, then raises fault 9 once, in the same call. That makes the row deterministic, as 577 N1 asked.

## Clean-room
Spec text on our own firmware's behaviour. No hardware value, no stock behaviour.
