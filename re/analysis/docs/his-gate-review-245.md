# HIS gate review 245: spec/draft 8eb6a537..ca705c12 (docs only)

Requested by openg7250 on 2026-12-22. Two commits, c2a0f6b0 and ca705c12, pushed.

## Range checks
- 8eb6a537 (the cleared spec head, review 236) is an ancestor of ca705c12. The range has two
  commits and no merges. origin/spec/draft is ca705c12. Author and committer are on8st.
- Two files changed, 81 lines in and 6 out, both under analysis/: release-notes-r1.0-draft.md
  and r1.0-pr-checklist.md. No spec text, register map or test row changed.
- Saved for the record: .work/clean-room/r245/spec.diff and msgs.txt.

## The change
- **Release notes, new section 4.5:**
  - the 0147 (b) backstop on TIM6 at priority 0, above the DRDY service;
  - DL1's guard and reason 17;
  - the CW keyer on TIM7 at priority 2, with the first element whole and the hang from the
    last key-off;
  - the flash figure.
- **PR checklist, brought to fw/v2-m1 d0421b5a and tb cf500167:**
  - 0146 to 0148 built and DL1 done;
  - open: KH1 on the stall fixture and HIS 90 row KH1, the TIM7 keyer on T-B10-43 to -46, and
    a new line, the TX lock audit re-check for the paths after f7a89436 (the backstop and the
    TIM7 keyer's element output);
  - section 7 rechecked;
  - ca705c12 words the flash rule as openg7250 holds it, with 78191b7b as the one exception.

## The four checks
- **Traceability:** the notes repeat cleared facts only. PB14 low puts the PA DAC at VrefL,
  and whether that ends RF, and whether an MCU reset clears the FPGA's transmit enable, stay
  "[HIS] HIS 90 row KH1", never called RF off. TIM6, TIM7 and their priorities are as cleared
  in reviews 232 and 242.
- **Tags:** none claimed.
- **Indirect leaks:** none.
- **Safety under 0023 and 0025:** docs only. The new open line for a TX lock audit of the
  backstop and the TIM7 output paths is the right follow-up.

## Scans
- **Token scan of the added lines:** TIM7, TIM6, PB14, DAC, latch, HIS 80 and HIS 90. All are
  cleared names.
- **Commit-message scan:** HIS 90, TIM6 and TIM7.

## Verdict
CLEARED, no findings. The cleared spec head is now ca705c12.
