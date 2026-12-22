# HIS gate review 233: spec/draft 6775dca2..ba97dbad (A3.6 above DRDY, editorial)

Requested by openg7250 on 2026-12-22. One commit, ba97dbad, pushed.

## Range checks
- 6775dca2 (the cleared spec head, review 228) is an ancestor of ba97dbad. The range has one
  commit and no merges. origin/spec/draft is ba97dbad. Author and committer are on8st.
- Three files changed, 27 lines in and 10 out: decisions/0147, spec/CHANGELOG.md and
  spec/network-interface.md.
- Saved for the record: .work/clean-room/r233/spec.diff and msgs.txt.

## The change
- **A3.6 "Stall while keyed":** the check runs on its own timer interrupt, above every task
  and every interrupt of the network, DUC and FPGA bus handling, the DRDY service included. It
  uses no lock any of them holds.
- **0147:** option (a) uses the same words, with a dated note of 2026-12-22 (emu's EXTI15_10
  livelock snapshot) and its Cost line.
- **T-A3-82 case (e):** a DRDY interrupt that never ends, if the fixture can raise it, judged
  as in (a).
- **A3.10 (DL1):** the radio's own sample-ready service MUST NOT delay the safety timing
  either. Past a fixed budget per millisecond it sheds edges, and the samples lost are
  unintended losses of B11.7.

This matches the design that openg7250 decided for review 232 from my DL1 view.

## The four checks
- **Traceability:** no new hardware statement. EXTI15_10 and DRDY are product names already
  in the spec. PB14 and the DAC are as cleared in review 226.
- **Tags:** none claimed.
- **Indirect leaks:** none.
- **Safety under 0023 and 0025:** the change makes the backstop hold in the livelock emu
  found, and it adds the DRDY budget so the sample-ready service cannot delay the safety
  timing. Both are on the safe side.

## Scans
- **Token scan of the added lines:** PB14, DAC and EXTI. All are cleared names.
- **Commit-message scan:** EXTI.

## Note (not a finding)
- **N1:** the text frees the check from the handling's tasks, interrupts and locks, but not
  from a time base that the handling can starve.
  - The vendored embassy time driver extends a 16-bit counter by its own half-period
    interrupts. If those run at or below the DRDY service, a livelock makes now() run late or
    stand still, and the backstop's stamps would never age.
  - My view for review 232 already asks fw-m4 for the backstop's own millisecond counter. A
    later editorial pass can add to A3.6: "and measures time on a base that handling cannot
    hold off".

## Verdict
CLEARED, no findings. The cleared spec head is now ba97dbad. N1 is editorial, and fw's side
is checked in review 232.
