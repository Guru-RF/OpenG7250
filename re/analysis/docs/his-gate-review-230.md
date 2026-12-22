# HIS gate review 230: emu/bench 7ece38d3..58fb76a5 (watchdog snapshot)

Requested by openg7250 on 2026-12-22. One commit, 58fb76a5, pushed. It is a diagnostic for
the T-B6-09 hang, which no PC sampler has caught (0 of 3 runs).

## Range checks
- 7ece38d3 (the cleared emu/bench head, review 212) is an ancestor of 58fb76a5. The range has
  one commit and no merges. origin/emu/bench is 58fb76a5. Author and committer are on8st.
- Five files changed, 111 lines in and 5 out, all under re/emu:
  - docs/IWDG-model.md and docs/PRODUCT-RUNNER.md;
  - models/csharp/G7250BenchAgent.cs and G7250Iwdg.cs;
  - tests/baseline/sock_diag_check.py.
- Saved for the record: .work/clean-room/r230/emu.diff and msgs.txt.

## The change
- **The hook:** G7250Iwdg gets a BeforeWatchdogReset Action, called only for cause "wdt"
  (the counter at 0, or the fixture reset.wdt), before the reset is requested.
- **The snapshot:** the bench agent sets the hook at every boot, and only when
  G7250_WDT_SNAPSHOT=1. It then writes a wdt_snapshot trace record with:
  - PC, LR, SP, xPSR and IPSR (xPSR bits 8:0);
  - the 64 words above SP;
  - up to 16 code-like words among them (odd values between 0x08000000 and 0x08100000, the
    main flash).
  With the variable unset the hook stays null, so nothing changes.
- **SOCK_DIAG's PC sample** also carries LR and IPSR.
- **Self-check:** sock_diag_check case (5) runs T-EMU-10's reset.wdt with and without the
  variable (m1_smoke [2zy]).

## The four checks
- **Traceability:** no hardware statement. The flash and RAM addresses in the test and the
  agent (0x08000000, 0x08100000, 0x20000000, 0x38100000) and the IPSR mask are public
  STM32H7 and Arm facts, used here only as filters.
- **Tags:** none claimed.
- **Indirect leaks:** none in the diff or the message. See N1 for how the snapshots are
  handled.
- **Safety under 0023 and 0025:**
  - It is an emulator-only diagnostic, off by default, never in a counted run, and it adds
    nothing before the expiry.
  - ON8ST's stock rule was met: the stock V1.0.1 rate probe gave the same results before
    and after, with the snapshot off and on, and rx_fixtures_check passed 10 of 10 each.
  - Whole smoke ALL PASS.

## Note (not a finding)
- **N1:** with the variable on, a snapshot taken on a stock image holds that image's PC,
  stack and code addresses, which are stock internals.
  - Such snapshots stay on the RE side (re/emu, the lane's .private).
  - Only snapshots of product images go to fw-m4, tb or any product-side reader.
  - The stock probe that ran with the snapshot on was a rate probe, which should not reach
    a watchdog expiry. If one ever does, its snapshot is RE-only material.

## Verdict
CLEARED, no findings. The cleared emu/bench head is now 58fb76a5. N1 goes to emu.
