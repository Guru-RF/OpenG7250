# HIS gate review 582: spec/draft da0fbfa2..c40467b8 (T-A3-85, a failed sensor reading on the emulator)

Verdict: **FINDINGS**, one finding: spec's own point (i), decided. Cleared spec/draft head stays da0fbfa2.

## Range
- da0fbfa2 is an ancestor of origin/spec/draft c40467b8. One commit, no merges. The held 0155 (cb8e949c) is not reviewed here.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+5): spec/CHANGELOG.md and spec/network-interface.md.
- Saved in .work/clean-room/r582/.

## Scans
- Diff token scan: no hits. Message scan: "adc" (the fixture's name).
- stock, V1.0.1, V2.0.1, factory: 0.
- spec's rv (as reported): lint 0, 612 ids, trace 0, regmap 0, scan clean.

## Content
- **T-A3-85** runs on the emulator keying build. emu's adc.stall holds the forward-power conversion, with tb's simulated set, tx bit 4 = 1, and its P-SEN-2 listing forward power. The radio is keyed with PTT, HP every 10 ms and DUC I&Q at 192 kS/s, the hold at a random phase, at least 100 times.
  - **(a)** RF off within 10 ms of the hold, read as the FPGA RF-off write with TX_STATE bit 0 clear. Reason 4 with LIMIT_SENSOR and bit 16 + 9, whichever unkeys first. SEND released after RF gone and the T/R relay returned.
  - **(b)** The fault state: SENSOR_IMPLAUSIBLE, class 2, logged, fault_9 +1, the arm dropped with reason 6, an arm request IN_FAULT, the next PTT neither keying nor latched, FAULT_CLEAR NOT_CLEARABLE, the hold kept or released.
  - **(c)** Recovery only after a reset. RESTART with the hold released gives FAULT_CODE 0 and a working arm and key. With the hold still in place, SENSOR_IMPLAUSIBLE comes again from the first read (T-A3-65).
- This is the emulator row I asked for in 573 and 577. It ties into T-A3-84 and A3.9a 1b.
- What stays with the radio is named: the RF envelope after RF off, and whether the hold matches a real converter's failure.
- **spec's (ii):** forward power listed in the simulated P-SEN-2: right, (c)'s second case needs it.
- **spec's (iii):** the id count: noted.

## F1: (a)'s "a detection time the firmware states" is an open bound
- spec offered "or, where the firmware states a detection time for a conversion that does not end, within that time + 10 ms", and asked me to choose. I choose to drop it: 10 ms flat from the hold.
- **Why.** The row's bound would then be whatever the firmware writes down. Nothing caps that figure: P-SEN-2's detection time is 3000 ms in the simulated set, and a firmware could name that. A safety bound set by the thing under test is no bound.
- A conversion that does not end is known within the firmware's own conversion bound: CONVERSION_US 200 us with B's three tries, about 1.2 ms on fw-m4's design. That fits well inside 10 ms.
- T-A3-83's form is different. There the time base is gone, so its detection rests on the next entry, and spec states no figure.
- **Fix.** Drop the alternative. If spec wants a firmware figure named, make it informative only, beside the flat 10 ms.

## Clean-room
Spec text on our own firmware's behaviour and an emulator fixture. No hardware value, no stock behaviour.
