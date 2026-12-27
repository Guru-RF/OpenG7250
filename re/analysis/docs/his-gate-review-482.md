# HIS gate review 482: tb/v1.1 3baf620f..720b3877 (the first emulator batch)

Verdict: **CLEARED**, no findings, one note (N1, for spec, answering openg7250's question).
Cleared tb/v1.1 head: 720b3877.

## Range
- 3baf620f is an ancestor of origin/tb/v1.1 720b3877. Two commits (f95e1425, 720b3877), no merges.
- Author and committer are on8st <258096273+on8st@users.noreply.github.com> on both.
- Eight files changed (+226 -45).
- Saved in .work/clean-room/r482/.
- **Units:** I ran the full discover on a detached checkout of 720b3877, since removed: 2080 tests OK.

## Scans
- Diff token scan: no hits. Message scan: "register".
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: the two catalogue counts (59 to 58, 51 to 50), with `assertNotIn` T-A3-82 added.

## Content
- **f95e1425.** The B10 arm rows (T-B10-02, -05, -07, -12, -17, -20, -25, -27) also run on the emulator, through Owner.setup on emu-keys, each naming the emulator's limits as information. T-B10-07 now waits the keyed timeout in host time and radio time.
- **720b3877.** The B11 PTT rows (T-B11-02, -10, -11, -14, -15, -16) also run on the emulator. Each phase's packets are placed by one net.inject call on the radio's clock. Without net.inject it is a skip naming why, and a short placement fails ("net.inject placed the phase's packets"). The model and the radio keep the host's busy wait.
- The radio side is unchanged. These rows add emulator targets; none drops a radio target, except T-A3-82 below.

## openg7250's question: does dropping T-A3-82 from the needs-radio list lose anything the radio owes?
- **For the row itself, no.** T-A3-82 is A3.6 "Stall while keyed" on the emulator. Its text (spec, line 5380) needs the emulator's stall fixture (thread mode stopped at S), `hw.trace` and the backstop's bounds, and none of that can be done on a radio. Its target was always the emulator's. Its timeout of 3600 s fits 100 trials at two KTs.
- **What the radio owes is KH1,** not T-A3-82: whether PB14 low ends RF, and whether a processor reset alone clears the FPGA's transmit enable (HIS 90 row KH1, HIS 85; A3.6 says so; the checklist's KH1 item "waits on the radio").
- **N1 (spec).** KH1 has no row in analysis/radio-day-checklist.md or in measurement-protocols.md. The tb radio list was perhaps the only place it was linked to a radio step.
  - Add a radio-day row for KH1: PB14 low while keyed at limited power on the bench, RF read at the load (the HackRF behind the attenuator) against the PA DAC's reset; then a processor reset alone with the FPGA's transmit enable set, RF read the same way. Hardware facts for the HIS, through the gate.
  - Then dropping T-A3-82 loses nothing.
  - Not blocking for this tb commit.

## Clean-room
Judging code. No stock behaviour.
