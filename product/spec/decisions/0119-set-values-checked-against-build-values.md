# 0119 — Set values checked against the build's board values

- Status: accepted (ON8ST, 2026-12-05, "0119 (a)", relayed by the openg7250 session); proposed 2026-12-05. From fw-m2's review of fw/v2-m1 (against spec/draft
  dcfccb3), point 2, relayed by the openg7250 session.
- Date: 2026-12-05
- Builds on: 0039 (calibration set), 0094 (b) (unit values in the set, board values in the build),
  0106 (encodings), 0116; A1.12 items 1 and 3; Table P-1 P-SEN-3 and P-RF-3; 0120 (proposed, a
  stored set this build does not accept).
- Question for ON8ST: is a set value that breaks a rule against a board value of the build refused
  with 48 when written, and counted as not held when a stored set meets a build it breaks (yes =
  (a))?

## Context

Table P-1 bounds P-SEN-3's threshold "above the carrier leakage with all-zero DUC samples, at or
below `P_rf_off`". Under 0094 (b) P-SEN-3 is a unit value, in the set, and P-RF-3 (`P_rf_off`) a
board value, in the build. The rule joins a set value to a build value, so it cannot be checked by
the set's encoding alone, and a build with another `P_rf_off` can meet a set written under an
earlier one. In P-RF-3's guard-time mode (mode 1) `P_rf_off` is 0 (Table P-4), so the rule read
literally would leave no threshold at all.

A threshold above `P_rf_off` means RF can count as gone (below `P_rf_off`) while the "RF while not
keyed" check does not yet fire, so a relay may move with RF present below the check's reach.

## Decision (proposed default, (a))

1. A rule of Table P-1 or Table P-4 that joins a set value to a board value is checked against the
   build's value. Today there is one: P-SEN-3's threshold at or below `P_rf_off`, which applies
   while the build's P-RF-3 is in mode 0; in mode 1 it does not apply, and the threshold's only
   bound is the carrier leakage.
2. At `SET_CALIBRATION`, while the build holds the board value, a set that breaks such a rule gets
   48 and changes nothing (A1.12 item 1). While the build does not hold it, the rule is not checked
   then.
3. At every start, a stored value that breaks such a rule against this build counts as not held
   (A1.12 item 3; 0120), so `tx` bit 4 stays 0 until a set that keeps the rule is written. It is
   logged once per start.

## Alternatives considered

- (b) Check only at the write. A set written before the build held P-RF-3, or under another build,
  could then hold a threshold above `P_rf_off` and still count for bit 4.
- (c) Make P-SEN-3 a board value as well. That is a change to 0094 point 6 before the measurements
  show whether it differs per unit.

## Cost

- Spec text: A1.12 items 1 and 3 (a sentence each), Table P-1 P-SEN-3 (the rule in mode 0 only),
  and one test: with a simulated build P-RF-3 in mode 0, `P_rf_off` 500 mW, a set with a P-SEN-3
  threshold of 600 mW gets 48; a stored one (written under a build without P-RF-3) counts as not
  held and `tx` bit 4 stays 0.
- Firmware: the check at the write and at start.

## Consequences

- Spec A1.12, Table P-1 P-SEN-3, Annex X3 (one T-A1 test).

## Sources

- Spec A1.12, Table P-1 (P-SEN-3, P-RF-3), Table P-4, Table A3-2 "RF while not keyed"; decisions
  0039, 0094, 0106, 0116; fw-m2's review, as relayed.
