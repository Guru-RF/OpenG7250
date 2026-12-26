# HIS gate review 360: spec/draft f76b2e15..398187bb

Verdict: **CLEARED**, no findings. 358 N2's spec part is closed. One note (N1).
Cleared spec/draft head: 398187bb.

## Range
- f76b2e15 is an ancestor of origin/spec/draft 398187bb. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+7 -2): analysis/radio-day-checklist.md (section 3) and spec/CHANGELOG.md.
- Saved in .work/clean-room/r360/.
- openg7250 reports ff ok, lint 0 of 609, trace 0 and scan clean.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
- **358 N2. Closed for spec.** Section 3 gains a row: T-A3-81 (a) again on the radio, because fw's upper bound rests on an assumed 5 ms longest tick gap and the emulator's times are a floor (0149). The row measures:
  - the latest RF off after the owner's last High Priority packet's arrival, against `KEYED_TIMEOUT` + 10 ms (B10.5);
  - at 500 ms and at a written 100 ms;
  - beside a DUC stream, with the stop at a random phase;
  - unkey reason 2, with the arm kept;
  - the latest trial judged, not the mean.

  A late trial is a firmware finding before r1.0's radio sign-off.
- **The intro.** Section 3's intro now says that the last row was asked by a gate review, not named in the HIS. That is correct traceability: the row is about our own firmware's timing, not a hardware fact.
- **Safety.** The step is keyed at limited power, within the 5 W cap, under the reserved bench's condition (0.2a), after step 6. The HackRF reads through the 60 dB attenuator or a scope at the load. Each trial ends in the keyed timeout's own unkey, so the radio is never left keyed. 0093, 0105's caps, 0023 and 0025 stand.
- **Clean-room.** A test of our own firmware on the bench. No stock behaviour and no new hardware fact.

## Note
- **N1. Both times need one clock.**
  - The row reads RF off on the bench (the HackRF or a scope) against the last packet captured at the host. Those are two clocks. Host capture timestamps, and HackRF samples arriving over USB, can each be off by a millisecond or more. The tolerance being judged is 10 ms wide, and the margin on the radio may be small.
  - Suggestion: name the common time base. Options include:
    - a scope with one channel on the RF detector and one on a host output toggled when the last packet is sent;
    - or the HackRF capture started from the same host clock as the packet capture, with the offset measured once and logged;
    - and in either case, the uncertainty of the base written into the row's data file, so that a trial near the bound is judged with it.
