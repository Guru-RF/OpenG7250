# HIS gate review 577: spec/draft 074bdf0a..604f2bc3 (575 F1 and N1)

Verdict: **CLEARED**, no findings, one note. 575 F1 and N1 are closed. Cleared spec/draft head: 604f2bc3, which clears 32b32083..604f2bc3 as a whole (074bdf0a included). 367ba367 (0155) is held on top and is not reviewed here.

## Range
- 074bdf0a is an ancestor of origin/spec/draft 604f2bc3. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+20 -7): spec/CHANGELOG.md and spec/network-interface.md.
- Saved in .work/clean-room/r577/.

## Scans
- Diff token scan: no hits. Message scan: HIS-11 (a HIS reference).
- stock, V1.0.1, V2.0.1, factory: 0.
- spec's rv (as reported): lint 0, 611 ids (T-A3-84 new), trace 0, regmap 0, scan clean.

## Content
- **575 F1, closed.** "With that row's limit id" is gone. TX_STATE carries one limit id with unkey reason 4:
  - a failed reader unkeys with LIMIT_SENSOR (9), however many rows it makes unreadable. The ADC1 rows are named from HIS 85: a hardware fact already cleared;
  - a single row's value unknown for another reason unkeys with that row's own id;
  - LIMIT_STATUS bit 16 + n is set for every row tripped, LIMIT_SENSOR included.

  This is the rule I asked for, and it matches fw-m4's C.
- **575 N1, closed.** An input counts as absent only where HIS-11 records it so (the current row's "if any"). It never counts as absent because a build, a record field or a calibration set declares it, so that no build or set can turn a row off.
- **T-A3-84** (reference model, simulated set, tx bit 4 = 1, P-SEN-2 leaving forward and reflected power out):
  - (a) keyed, the reader fails: RF off within 10 ms, reason 4 with id 9 (not LIMIT_SWR), bits 16 + 9, 16 + 2 and each other served row set, the next PTT neither keys nor is latched;
  - (b) armed and unkeyed: the next PTT does not key;
  - (c) supply voltage alone unknown, before the detection time: id 5, bit 16 + 5 set, 16 + 9 clear;
  - (d) tx bit 4 = 0, values unknown for want of calibration only: no trip from this rule.
- **The two choices spec left to me:**
  - **(a) leaves the plausibility fault to T-A3-65 and T-A3-66:** agreed, with N1.
  - **(d):** agreed. It pins the "other than not calibrated" exception, and release and emulator builds already refuse every arm then (NOT_CALIBRATED).

## N1: (a)'s LIMIT_STATUS bits beside the plausibility fault
- In (a), PA temperature, supply and current are still listed in P-SEN-2. So SENSOR_IMPLAUSIBLE (class 2) may enter in the same tick as the trip, and the fault state unkeys too.
- (a) should say that the trip's reason 4 with id 9 and the LIMIT_STATUS bits are required whichever of the two comes first. Then a firmware whose fault path wins the race cannot leave the bits unset and still pass, and a correct one is not failed by the order.
- One clause for spec's next commit; not blocking.

## Clean-room
Spec text on our own firmware's behaviour; HIS 85 and HIS-11 cited, no new hardware value. No stock behaviour.
