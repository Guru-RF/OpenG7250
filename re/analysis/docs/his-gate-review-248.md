# HIS gate review 248: fw/v2-m4 3dc9ce64..8b798c0d (B2.3 flash-work hold)

Requested by openg7250 on 2026-12-22. One commit, 8b798c0d, pushed. It builds my B2.3-ab
answer of the same day, together with spec's P-ANT-1 comment correction.

## Range checks
- 3dc9ce64 (the cleared fw/v2-m4 head, review 246) is an ancestor of 8b798c0d. The range has
  one commit and no merges. origin/fw/v2-m4 is 8b798c0d. Author and committer are on8st.
- Five files changed, 76 lines in and 3 out: board/app/src fpga.rs and main.rs; crates/safety
  fpga_gate.rs; crates/radio regmap.rs (two comment lines); forbidden.rs.
- rgate-test-8b798c0d.log: 294 "test result: ok", FAILED 0, FULL-LINE-OK 2, ten RUN and ten
  CLIPPY-OK, "rgate: ended DONE code 0", ==COMMIT== 8b798c0d. Slot A 228972, unchanged.
- Saved for the record: .work/clean-room/r248/fw.diff and msgs.txt.

## Against my answer

| Point | In 8b798c0d | Met |
|---|---|---|
| The hold only with the gate open | hold_for_flash does Bus::open only if fpga_gate::permit() is Some; with no permit nothing is driven, and PE0 to PE10 are untouched as today (pinned) | yes |
| STB and CMD at their inactive level, no cycle open across flash work | Bus::open sets CMD and STB to !active, then their outputs, then D0-D7 to inputs (the order pinned) | yes |
| No DRDY service can open a cycle during the work | the hook runs inside flash.rs masked(), within interrupt::free, so it is masked before the hold and through the operation | yes |
| Written against HIS 80's MEDIUM polarity, a precondition of the permit | flash_hold_level_low requires strobe and CMD active-high; a const assert on CLEARED (None today) and on EMULATOR stops a build with the other polarity | yes |
| One call site, in the flash hook | the pin counts one hold_for_flash() call, in main.rs keep_time | yes |

The boot stage has no hook and never opens the bus. Every flash caller is thread mode, and
the hook is registered before the first flash writer and before any bus open.

## The four checks
- **Traceability:** the hold's level rests on HIS 80 "Bus cycle" F4-Q1 (active-high strobes,
  MEDIUM, rests on disassembly), the same basis as every bus cycle. It is confirmed by the HIS
  90 F4-Q1 capture before the permit is set (206 O2). The regmap change only corrects two
  comments from HIS-08 to HIS-06, as spec's P-ANT-1.
- **Tags:** none claimed.
- **Indirect leaks:** none.
- **Safety under 0023 and 0025:** with the gate closed nothing changes. With it open, no bus
  cycle spans flash work. PRIMASK also holds off the TIM6 backstop during the operation, but
  flash work never overlaps an arm (B2.3), so the backstop has nothing to act on then.

## Scans
- **Token scan of the added lines:** FPGA, STB, CMD and D0-D7 bus names (HIS 80), as cleared.
- **Commit-message scan:** the same names.

## Verdict
CLEARED, no findings. The cleared fw/v2-m4 head is now 8b798c0d. T-B5-22's reference-model
case on emu follows with the next set.
