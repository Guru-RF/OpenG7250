# HIS gate review 607: fw/v2-m4 08fa2302..ab14a0d7 (605 N1 on the image's fields, comments only)

Verdict: **CLEARED**, no findings.
- This closes 605 N1's firmware part. The bench part closed in 608; the emulator's bound sentence is with emu.
- Cleared fw/v2-m4 head: ab14a0d7.
- The radio hold carries over unchanged. This is comments only, flash +0.

## Range
- 08fa2302 is an ancestor of origin/fw/v2-m4 ab14a0d7. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files: board/app/src/p2.rs, crates/radio/src/mgmt.rs, crates/safety/src/wdg_gap.rs. +26, -6.
- Every added and removed line is a comment or doc-comment. I checked by filtering the diff for non-comment lines, and there are none.
- Saved in .work/clean-room/r607/.

## Scans
- **Token hits:** TIM6 (our own backstop clock, a generic timer name).
- stock and similar words: 0.
- No asserts removed.

## Full line (fw-m4's log rgate-test-ab14a0d7, job mybkhntl)
- ==COMMIT== ab14a0d7ecef.
- 325 "test result: ok", no FAILED, 12 CLIPPY-OK, FULL-LINE-OK twice, 13 ==RUN==. DONE code 0, after 15 min.
- Flash: A and B each 225940, +0.
- check-flash-poll lines present on boot, A and B.
- check-no-sleep-in-handler lines now in the log: A and B, 1 sleep instruction each, in the thread executor's loop.
  - The five test image sets' sleep checks run at their own image-set builds (build.sh, beside each faultmask check). They are checked at the set review.

## Content
- **mgmt::Stats** names the five fields that time stretches which can span the executor's WFE: hp_gap_max_us, hp_gap_beside_us, limits_gap_max_us, drdy_gap_max_us, wdg_gap_max_ms.
  - It states 605 N1's bound: after a wake, a read lags true time by at most min(the wait, the instructions since the wake divided by MIPS), in the short direction, until the next sync.
  - It states the rule: a row judging one of these on the emulator reads it on virtual time (hw.pcgap) or allows the bound.
  - Each field's doc points to it.
- **wdg_gap_max_ms** (mgmt.rs and wdg_gap.rs) is on the DWT cycle counter. That counter may stop in sleep with the core clock gated, and the watchdog task sleeps between refreshes. So on the radio the figure is a lower bound, short by the time slept.
  - This matches my 31 Dec answer. Nothing in the tree cites a radio reading as refresh margin.
  - The wdg_gap.rs note that DL1's spans on the same counter have no sleep in them points to the 604 check.
- **The other four fields are not on the DWT counter.** I checked this, so they need no lower-bound statement:
  - limits_gap_max_us is on TIM6, as the doc says.
  - drdy_gap_max_us is DrdyWatch's figure, timed on TIM6 and the backstop counter in rx.rs.
  - hp_gap uses embassy's clock (crate::now).
  - Only 605 N1's emulator lag applies to them, and that is what the comments say.
- **p2.rs ddc0_slot:** hp_gap_beside_us is read on virtual time or with the wake lag allowed.
- **fw-m4's corrected answer:** 601 N2's span can include a WFE (a management reply's 1 ms wait). Emu reads 601 N2 on hw.pcgap, virtual time, so the lag does not reach it. 601 N2 stays open for its measure.

## Clean-room
- Comments in our own firmware.
- The only hardware basis is generic Cortex-M7 behaviour: the cycle counter may stop when the core clock is gated in sleep.
- No stock behaviour, sequence or value. The emulator is named only by bench terms (virtual time, hw.pcgap).
