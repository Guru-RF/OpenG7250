# HIS gate review 279: fw/v2-m4 bcec14b3..7fba7df5 (TX lock audit section 11, docs only)

Requested by openg7250 on 2026-12-23. One commit, 7fba7df5, pushed. It is the TX lock audit
re-check for the paths after 3dc9ce64, as spec's checklist asks.

## Range checks
- bcec14b3 (the cleared fw/v2-m4 head, review 278) is an ancestor of 7fba7df5. The range has
  one commit and no merges. origin/fw/v2-m4 is 7fba7df5. Author and committer are on8st.
- One file changed, 20 lines in: product/firmware/docs/tx-lock-audit.md. No code changed.
- rgate-test-7fba7df5.log: 315 "test result: ok", FAILED 0, FULL-LINE-OK 2, eleven RUN and
  eleven CLIPPY-OK, "rgate: ended DONE code 0", ==COMMIT== 7fba7df5. Slot A 229004, the
  header step only.
- Saved for the record: .work/clean-room/r279/fw.diff and msgs.txt.

## The change
Section 11 covers each path added since 3dc9ce64: whether it can raise the drive or key while
TX is locked, its guard, where it sits, and its tests.

| Path | Audit says | Matches my review |
|---|---|---|
| Flash-work hold (8b798c0d) | with interrupts masked, CMD and STB to their inactive level, then outputs, then D0-D7 to inputs; only with a bus permit, none in a release; latches no command | 248 |
| Forbidden-command mask and the DRDY cost levers (eec20e76) | the same codes, still before the latch; the rest is on the receive path | 257 |
| Unused EXTI vectors masked (6d5b7890) | it removes paths; it moves no pin and makes no permit | 261 |
| DMA vectors at 1, priorities before interrupts are enabled (dedd9601) | the interrupt layout of A3.6 only; TIM6 alone at 0 | 268 |
| Threshold-mode keying build (45e5017c) | not in a release or a measurement build; the emulator's identity is checked at every key; only P-RF-3 changes | 272 |

faaee627 (a build check) and bcec14b3 (the measurement folder's merged ELF, build.sh only) are
rightly on no audited path.

None of the paths makes a permit, calls key, or writes the drive, the bias, a T/R line or an
FPGA command. I checked that the 11 long test and pin names section 11 cites each exist as a
function at 7fba7df5.

## The four checks
- **Traceability:** no hardware statement beyond cleared names (HIS 80's F4-Q1 polarity and
  PE0 to PE10, PB14, the EXTI, DMA and TIM names).
- **Tags:** none claimed.
- **Indirect leaks:** none.
- **Safety under 0023 and 0025:** the audit closes the checklist's line for these paths.

## Scans
- **Token scan of the added lines:** bias, HIS 80, latch, PE0, PE10, EXTI, DMA, TIM6, TIM7,
  TIM8 and PB14. All are cleared names.
- **Commit-message scan:** DMA, EXTI, TIM6, bias and latch.

## Verdict
CLEARED, no findings. The cleared fw/v2-m4 head is now 7fba7df5.
