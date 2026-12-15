# HIS gate review 143: fw/v2-m4 438ef563..8f62d9e2 and images 8f62d9e2-repro, -emu-keys, -emu-ddc0

Requested by openg7250 (15 Dec). Cleared m4 head before: 438ef563 (review 140).
Gap check: `git log 438ef563..8f62d9e2` holds exactly 8f62d9e2, no merge; 438ef563 is its parent; 8f62d9e2 is origin/fw/v2-m4.

## Scope (8f62d9e2)

- net.rs: every pass of the net loop starts with `embassy_futures::yield_now().await`, so the watchdog task (the IWDG's only feeder) runs while a stream keeps every pass busy; GET_STATS takes wdg_gap_max_ms.
- update.rs: `watchdog_petted` keeps the longest gap between two refreshes (WDG_GAP_MAX_MS); `watchdog_gap_max_ms()`.
- radio mgmt.rs: Stats.wdg_gap_max_ms; OWN_NAMES 14 -> 15; the stats list and the server's start value. tests/mgmt.rs: the room test sets the new field to u64::MAX.
- layout forbidden.rs: two pass-loop anchors follow the new first line; a new pin test that the loop's first statement is the yield, the stats line is present, and `watchdog_petted` is called once, right after `wd.pet()`, in `async fn watchdog(`.

## Checks

1. Token scan (r67 scan.py) over the added lines: no hit. The only chip name nearby (CH394) is on an unchanged context line.
2. IWDG, the 2000 ms timeout and the 250 ms refresh period: IWDG is the MCU's own watchdog, already named in fw before this range (`IndependentWatchdog`, IWDG1). 2000 ms is fw's own constant `wdg::TIMEOUT_MS` in board/common/src/wdg.rs, and 250 ms is fw's `WDG_PET` in main.rs. Both existed before this range, and neither is a stock-firmware value. No new pin, register or address.
3. The reason given (with a DUC stream on 1029 the MCU reset 2 s in) is an emulator observation of fw's own code, not stock behaviour. No HIS content.
4. Safety (0023, 0025): the yield adds a scheduling point only. The safe-state check in the watchdog task now runs under load where before it was starved, which helps safety. The order of the pass after its first line is unchanged (the forbidden.rs anchors still hold). No risk.
5. Full line: g7250-fw-m4 .work/logs/rgate-test-8f62d9e2.log has 237 "test result: ok", 0 FAILED, FULL-LINE-OK, and "rgate: ended DONE code 0".

## Images

| Image | BUILD.txt | Sums |
|---|---|---|
| 8f62d9e2-repro | revision 8f62d9e206, repro yes, build_prf3 none | SHA256SUMS 24/24 OK |
| 8f62d9e2-emu-keys | emu_keys_build true, build_prf3 mode1, revision 8f62d9e206, repro yes | EMU-SHA256SUMS 8/8 OK |
| 8f62d9e2-emu-ddc0 | emu_ddc0_build true, build_prf3 none, revision 8f62d9e206, repro yes | EMU-SHA256SUMS 8/8 OK |

Build log g7250-fw-m4 .work/logs/build-8f62d9e2-set.log: "no test text" x17, "out/ holds exactly what SHA256SUMS lists", and all 40 hashes present. "rgate: ended DONE code 0" is in rgate-image-8f62d9e2-set.raw.

## Verdict

CLEARED, no findings. Images 8f62d9e2-repro, -emu-keys and -emu-ddc0 are cleared for the count. Cleared fw/v2-m4 head: 8f62d9e2. The watch item for 0142 (not yet in spec/draft) stays open.
