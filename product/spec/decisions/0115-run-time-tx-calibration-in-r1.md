# 0115 — Run-time TX calibration in r1.0

- Status: accepted (ON8ST, 2026-12-05, "accept every proposed decision as the answer sheet recommends", relayed by the openg7250 session); proposed 2026-12-01. From the answer sheet item 53 (S2, fw's check of
  the release notes against the firmware as built), on a backlog request relayed by the openg7250
  session.
- Date: 2026-12-01
- Builds on: 0036 (transmit is part of r1.0, armable only once calibrated), 0035 (freeze rule),
  0039 (calibration set), A1.12 item 3, design note §6 (M4), 0094 (unit and board values,
  proposed), 0109 (closing M4, proposed).
- Question for ON8ST: does r1.0 include the run-time TX path, so that record `tx` bit 4 is set
  from the stored calibration set as A1.12 item 3 says, and M4 is part of r1.0 as 0036 says
  (yes = (a))?

## Context

A1.12 item 3: record `tx` bit 4 is 1 exactly when the stored set holds every parameter of the
freeze rule, and the arm is then no longer refused with `NOT_CALIBRATED`. 0036: transmit is part
of r1.0, armable only once calibrated; design note §6 makes r1.0 M1 to M5, transmit included.

r1.0 as built (fw/v2) has no run-time TX path. Its TX calibration is fixed at build time, `tx`
bit 4 is never set at run time, and every arm gets `NOT_CALIBRATED`. A compile-time assertion stops
a calibrated build until the A3.9a key sequence is written (fw's SAFETY.md). fw's PLAN 33 holds the
run-time path, waiting on ON8ST. So as built, no unit running r1.0 can ever transmit, and r1.0
differs from A1.12 item 3 and from 0036.

## Decision (proposed default, (a))

1. r1.0 includes the run-time TX path:
   - the firmware reads the stored set at start;
   - `tx` bit 4 follows A1.12 item 3 (under 0094 (b), with the build's board values);
   - the A3.9a key sequence, the relays and settle, and the drive (0085, 0086) are built;
   - M4 is closed as 0109 says.
2. r1.0 is released only once M4 is closed. Until then the work is a pre-release, and the release
   notes say "transmit locked" (`analysis/release-notes-r1.0-draft.md` 4.2).

## Alternatives considered

- (b) r1.0 ships with transmit locked, and transmit moves to a later release. Then:
  - 0036 and design note §6 change: r1.0 is M1–M3 and M5;
  - A1.12 item 3 names r1.0 as a build whose bit 4 is always 0;
  - the release notes say no unit can transmit in r1.0.

  It releases sooner, but it is a decision against 0036, and a host sees an arm that can never be
  accepted.
- (c) Release r1.0 with transmit locked, and add the run-time path in an r1.x update without a
  spec change, as a deviation of r1.0. This is (b) without naming it, so it is not recommended.

## Cost

- (a): fw-m3's M4 work (`analysis/m4-firmware-tx-path.md`), the radio days for the Annex P values
  (`analysis/measurement-protocols.md`), and the M4 evidence (0109). r1.0 waits for all three.
- (b): text changes to 0036, the design note and A1.12 item 3. No firmware change: fw/v2 already
  behaves so.

## Consequences

- (a): no spec text change; r1.0 conforms to A1.12 item 3 and 0036 as they stand. fw PLAN 33
  starts.
- (b): decision 0036 is amended, and design note §6 (r1.0's content) and A1.12 item 3 (a sentence
  on r1.0) change.
- Tests:
  - T-A1-63 (a complete set sets bit 4 from the next session) and T-B4-18 (bits 0–3 = 1, bit 4
    = 0 without a complete set) hold under both;
  - under (a), the keyed T-B10 and A3 tests apply to r1.0 on the radio, closing M4 (0109);
  - under (b), they apply to the later release, and T-B10-41 and -42 (TX frozen) describe every
    r1.0 unit.

## Sources

- Spec A1.12, A3.9a, B10.2, Annex P (freeze rule); design note §6; decisions 0035, 0036, 0039;
  0085, 0086, 0094, 0109 (proposed); fw's check of the release notes (S2) and SAFETY.md (dca1af2);
  `analysis/on-answer-sheet.md` item 53; `analysis/m4-firmware-tx-path.md`.
