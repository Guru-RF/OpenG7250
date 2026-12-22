# HIS gate review 236: spec/draft ba97dbad..8eb6a537 (editorial)

Requested by openg7250 on 2026-12-22. One commit, 8eb6a537, pushed.

## Range checks
- ba97dbad (the cleared spec head, review 233) is an ancestor of 8eb6a537. The range has one
  commit and no merges. origin/spec/draft is 8eb6a537. Author and committer are on8st.
- Four files changed, 31 lines in and 12 out: spec/network-interface.md, spec/CHANGELOG.md,
  analysis/release-notes-r1.0-draft.md and analysis/r1.0-pr-checklist.md.
- Saved for the record: .work/clean-room/r236/spec.diff and msgs.txt.

## The change
- **A3.6 "Stall while keyed" (review 233's N1, met):** the check now also measures time "on a
  base that handling cannot hold off (so a livelock ... cannot starve it or stop its clock)".
  The CHANGELOG gives the reason: a time driver extended by its own interrupts can be starved
  by a sample-ready livelock.
- **Release notes for 0147 (b) and 0148 (c):**
  - the status line (0122 to 0148);
  - the backstop: drive and bias at VrefL and a reset about 525 ms after the last packet at
    the default KEYED_TIMEOUT, or 20 ms after the limits' tick stops;
  - the reason 17 pause;
  - 4.1: the open radio check, citing HIS 90 row KH1;
  - 4.3 for hosts: the keyed-stall fault after a restart, and DDC0 below 5 ms ahead.
- **Checklist section 2.**

## The four checks
- **Traceability:** the release notes state the backstop as "the drive and bias at VrefL
  (PB14 low)" and say that whether this ends RF is a radio check (HIS 90 row KH1). That matches
  HIS 85's KH1 bullet and does not claim RF off. PB14 is already in the product spec's Table
  A3-6b. No new hardware statement.
- **Tags:** none claimed.
- **Indirect leaks:** none.
- **Safety under 0023 and 0025:** the A3.6 change closes the time-base gap (review 233 N1), on
  the safe side. The host notes tell hosts that a keyed-stall is a firmware defect, not their
  keyed timeout.

## Scans
- **Token scan of the added lines:** bias, PB14, HIS 80 and HIS 90. All are cleared names.
- **Commit-message scan:** HIS 90.

## Verdict
CLEARED, no findings. Review 233's N1 is met. The cleared spec head is now 8eb6a537.
