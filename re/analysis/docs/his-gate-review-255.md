# HIS gate review 255: spec/draft a2aa18f6..f9bcd19c (0149 (a1) applied)

Requested by openg7250 on 2026-12-22. One commit, f9bcd19c, pushed. ON8ST accepted 0149
option (a1), and this commit applies it.

## Range checks
- a2aa18f6 (the cleared spec head, reviews 253 and its extension) is an ancestor of f9bcd19c.
  The range has one commit and no merges. origin/spec/draft is f9bcd19c. Author and committer
  are on8st.
- Six files changed, 48 lines in and 21 out: network-interface.md, CHANGELOG.md,
  traceability-auto.md, decisions/0149, the release notes and the checklist.
- Saved for the record: .work/clean-room/r255/spec.diff and msgs.txt.

## The change
- **A3.10:** at the 64 MHz core clock of this version, the DRDY service alone exceeds the
  budget at 192 ksps (about 550 us a ms on the emulator build, more on the radio). Each loss is
  marked and counted: byte 30 bit 0, the skip, rx_lost and rx_late. 96 and 48 ksps fit.
- **B6.7:** 48 and 96 ksps without loss; 192 offered with counted losses (ddc_rates 0x07).
- **T-B6-09:** 192 is judged by the marks.
  - Every loss is a skip with byte 30 bit 0, in rx_lost and in rx_late.
  - There is no skip without the bit, and no counter rise without a skip.
  - The loss stays within the budget's share.
  - The keyed case is unchanged.
- **Also:** Annex X1 D36, release notes 4.1 ("use 96 for gap-free reception"), and the
  checklist (fw cost work (iii) and (iv), no clock code).

## The four checks
- **Traceability:** no hardware statement. 64 MHz is the project's own HSI clock (fw since
  the start). The 550 us figure is fw-m4's count on the emulator build, said as such.
- **T-B6-09 against the code (faaee627):** a shed block raises rx_lost through push_lost and
  samples_lost (pinned in review 254). rx_late rises in DrdyWatch::long_loss together with the
  Service::Lost it returns (ddc.rs, the late counter incremented beside the loss). So "no
  counter rise without a skip" and "every skip in both counters" can hold, as the test asks.
- **Tags:** none claimed.
- **Indirect leaks:** none.
- **Safety under 0023 and 0025:** no clock change; the losses are stated and counted, never
  hidden. A3.10's safety timing is unchanged.

## Scans
- **Token scan of the added lines:** MHz (the core clock) only.
- **Commit-message scan:** MHz.

## Verdict
CLEARED, no findings. The cleared spec head is now f9bcd19c.
