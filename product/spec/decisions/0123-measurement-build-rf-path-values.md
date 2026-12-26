# 0123 — RF-path values of a measurement build

- Status: accepted (ON8ST, 2026-12-06, "0123 (a)", relayed by the openg7250 session); proposed 2026-12-06. From fw-m2's report on the measurement-build route
  (g7250-fw-m2 `.work/reports/m4-measurement-route.md`, against spec/draft dcfccb3 and fw/v2-m2
  86430f2), relayed by the openg7250 session.
- Date: 2026-12-06
- Builds on: 0105 (measurement build), 0112 (its bias), 0094 (b) (unit and board values), 0116
  (P-RF-3), A3.1a, A3.1b, A3.9a items 2 and 3, B10.2 item 3, B10.5; Table P-1 P-RF-1 to P-RF-3;
  [HIS] HIS 85 (chain A: bits 0–6 one TX low-pass filter each, bit 7 T/R; relay settle a radio
  check).
- Question for ON8ST: does a measurement build take provisional RF-path values, derived from the
  unkeyed relay checks done before the first keyed step, so that the keyed calibration steps can
  run (yes = (a))?

## Context

A measurement build accepts an arm without a complete set while its flag is set (B10.2 item 3;
Annex P "Measurement build"). Every other condition of B10.2 and A3.1a stays in force, among them
the RF path ready for the TX frequency (A3.1a, A3.1b), which needs the filter plan (P-RF-1), the
relay settle time (P-RF-2) and the RF-gone guard (P-RF-3). Annex P gives the measurement build
provisional values only for S2, T3 and the maximum continuous TX time ("each stricter than any
expected final value"). P-RF-1 and P-RF-3 are board values the build does not hold; P-RF-2 is a
unit value an incomplete set may lack.

So under the flag the arm is accepted but no TX request keys, and the keyed steps of the
measurement protocols (P-SEN-1 with RF on, P-PWR-1, P-PWR-5, P-SEN-3, protocol 4's decay) cannot
run on any build. fw-m2's report shows this on fw/v2-m2.

The relay facts can be measured without RF: HIS 85 names the radio check (a scope on the relay
lines over a band change; a click per chain A bit), and the T/R lines can be driven unkeyed into
a dummy load with no drive.

## Decision (proposed default, (a))

1. A measurement build holds provisional RF-path values, built into it and never into a release,
   each at least as strict as the final value can be:
   - **P-RF-1**: Table P-1's placeholder, each `tx_band` entry its own RF-path state (so every band
     change while keyed unkeys, A3.9). The chain A TX low-pass bit of each band is the one the
     unkeyed relay check confirmed for it; a band with no confirmed bit is not keyable in the
     measurement build, as a band at 0 W (0084).
   - **P-RF-2**: `t_settle` the longest settle time measured on the relay lines in the unkeyed
     check, plus the protocols' margin of 10 % (O5); re-command before settled: no.
   - **P-RF-3**: mode 1, a guard time `t_rf_off` = 98.75 ms − the provisional `t_settle`, the
     longest guard B10.5 allows. If that is not above 0, the measurement build does not key.
2. A P-RF-2 held by the stored set is used in place of the provisional one, as the bias of 0112.
3. Until the unkeyed relay checks are done and their values built in, the measurement build does
   not key: the RF path is not ready, as today.
4. `analysis/measurement-protocols.md` gains the unkeyed RF-path checks as the first step before
   any keyed step (protocol 0).
5. Everything else of 0105 is unchanged: the 5 W cap, the drive cap, the provisional limits, the
   bench conditions, and no measurement build is ever a release.

## Alternatives considered

- (b) No provisional RF-path values: P-RF-1 to P-RF-3 are fixed in Table P-1 by a spec change from
  the same unkeyed checks and the HIS, and built into the measurement build as board values (P-RF-2
  as a board value until the set holds it). The same measurements, one more spec round before the
  first keyed step.
- (c) A measurement build keys without the RF path ready. Not safe: the tune carrier or the test
  signal could go through a wrong or open TX filter, or relays move under RF (A3.9).

## Cost

- Spec text: Annex P "Measurement build" (a paragraph), Table P-1 P-RF-1 to P-RF-3 (a note on the
  measurement build); `analysis/measurement-protocols.md` protocol 0.
- Firmware: the measurement build's provisional RF-path values, from the unkeyed checks; the board
  calls `set_relays` (fw's M4 step 3).
- Bench: the unkeyed relay checks on the first radio day (scope on the relay lines; no RF).
- Still needed besides this, as for any keying: the HIS pin facts (which T/R line is SEND, the
  chain B TX bits, the transmit enable in byte 0, PA10) and ON8ST's go for keying
  (`analysis/m4-test-needs.md` section 1).

## Consequences

- Spec Annex P, Table P-1 notes; `analysis/measurement-protocols.md`; no test text changes (the
  measurement build is not a release, and its tests are fw's host tests).

## Sources

- Spec Annex P "Measurement build", Table P-1 (P-RF-1 to P-RF-3), A3.1a, A3.1b, A3.9, A3.9a, B10.2,
  B10.5; [HIS] HIS 85; decisions 0084, 0094, 0105, 0112, 0116; fw-m2's report, as relayed;
  `analysis/m4-test-needs.md`.
