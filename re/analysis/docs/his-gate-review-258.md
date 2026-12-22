# HIS gate review 258: spec/draft f9bcd19c..3586205e

Requested by openg7250 on 2026-12-22. Two commits, 3a50cb83 and 3586205e, pushed.

## Range checks
- f9bcd19c (the cleared spec head, review 255) is an ancestor of 3586205e. The range has two
  commits and no merges. origin/spec/draft is 3586205e. Author and committer are on8st.
- Six files changed, 68 lines in and 32 out: network-interface.md, CHANGELOG.md,
  traceability-auto.md, decisions/0149, the release notes and the checklist.
- Saved for the record: .work/clean-room/r258/spec.diff and msgs.txt.

## The change
- **3a50cb83 (tb's questions after 0149 (a1)):** T-B10-55 (before the key and after the
  resume), T-B10-56 (the unkeyed half) and T-B10-57 judge DDC0 at 192 ksps by T-B6-09's
  marks.
  - T-B10-55's planned-pause skip is unchanged: byte 30 bit 0 clear, and neither rx_lost nor
    rx_late rises. Every counter rise must match a skip with the bit, and never the pause's
    skip.
  - T-B6-09's share becomes a number: at most 18 % on emulator builds. On the radio the bound
    is set after HIS 90 F4-Q1's bus timing, and until then the marks alone are judged.
- **3586205e (0149's correction after fw-m4's recount):**
  - The first count took the first-edge path. A dated note and a two-build table follow:
    8b798c0d gives 192 at 595 us a ms and 96 at 466 (102 % at the tolerance); eec20e76 gives
    192 at 546 and 96 at 417 (92 %).
  - A3.10 says about 550 from eec20e76 on. B6.7 and release notes 4.1 say 96 runs without loss
    from eec20e76 on.
  - T-B6-09's 18 % applies from eec20e76 on. At 120 % of the budget at the tolerance the loss
    is 1 − 1/1.2 = 16.7 %, so 18 % is a fair bound.
  - The checklist marks the levers done in eec20e76 (review 257), with an open line that the
    release image carries eec20e76 or later. (a1) is unchanged.

## The four checks
- **Traceability:** no new hardware statement. The figures are fw-m4's counts on the emulator
  build, said as such. HIS 90 F4-Q1 is cited for the radio bound, which is the right row
  (bus timing unknown).
- **Tags:** none claimed.
- **Indirect leaks:** none.
- **Safety under 0023 and 0025:** test judging and figures only. The loss stays counted and
  bounded, and the radio bound waits for a measured fact instead of guessing.

## Scans
- **Token scan of the added lines:** MHz, kHz, SPI6 and HIS 90. All are cleared names and the
  project's clocks.
- **Commit-message scan:** no hits.

## Verdict
CLEARED, no findings. The cleared spec head is now 3586205e.
