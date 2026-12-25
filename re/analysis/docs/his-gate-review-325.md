# HIS gate review 325: spec/draft 13cf89fe..258129ae

Requested by openg7250 on 2026-12-25. One pushed commit on the product side (the spec). It
changes the trigger for T-A3-79's second case: a drive change while keyed now means the host's
drive level, not a lower `LIMIT_FWD_POWER`.

## Range checks
- 13cf89fe, the cleared spec head, is an ancestor of 258129ae. origin/spec/draft is 258129ae.
- There is one commit and no merges. Author and committer are on8st.
- 3 files changed, 7 lines in and 2 out: network-interface.md (T-A3-79's row), CHANGELOG.md and
  traceability-auto.md.
- Saved for the record: .work/clean-room/r325/diff.txt and msgs.txt.

## Clean-room scan
The scan hits only T-A3-79's row text. There are no hits in the messages, and none for "stock",
"V1.0.1", "V2.0.1" or "factory".

## Content
- **The new trigger.** The test keys with High Priority drive level 255, also for the at-key
  case. While keyed, a packet with drive level 128 lowers the drive in force. If 128 is not
  below the capped drive under the simulated values, a lower level is used.
  - This is B10.8: byte 345 is honoured, and the drive in force follows the host's drive level.
  - The firmware's fault path at a drive DAC write is the one f2d99291 added (review 287).
- **Why `LIMIT_FWD_POWER` is no trigger.**
  - A3.4 rule 4, which I read at 258129ae: "at every key, before RF, the radio MUST cap the drive
    ... the closed loop of Table A3-2 stays as the backstop (0085)". So a lower limit caps the
    drive only at the next key.
  - While keyed, a lower limit acts only through the loop (REDUCE), and only once the measured
    power is above it. T-A3-81 (c) covers that path.

  So the old wording did not give the drive DAC write at a deterministic moment, and the
  correction is right.
- **Not applicable for some builds.** Under 0086, how the drive acts is the firmware's choice:
  DAC channel 1, scaling the samples, or both. A build that scales the samples alone writes no
  drive DAC at a drive change, so recording the case as not applicable there is consistent.
  openg7250 reports that fw-m4 confirms the emu-keys image writes the PA DAC on both a host drive
  change and REDUCE, so the case applies to the build under test.
- **Traceability.** 0086's row gains the A1–A3 reference. The CHANGELOG line is dated and
  credits tb's question.
- **HIS.** No HIS fact is added. The drive DAC is channel 1 of HIS 85 as cited before.

## Verdict
CLEARED, no findings. The cleared spec head becomes 258129ae.
