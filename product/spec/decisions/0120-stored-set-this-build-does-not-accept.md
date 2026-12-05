# 0120 — A stored set that this build does not accept

- Status: accepted (ON8ST, 2026-12-05, "0120 (a)", relayed by the openg7250 session); proposed 2026-12-05. From fw-m2's review of fw/v2-m1 (against spec/draft
  dcfccb3), point 3, relayed by the openg7250 session.
- Date: 2026-12-05
- Builds on: 0039 (calibration set), 0094 (b); A1.12 items 1 to 4; A1.8 (updates keep the set);
  the reading of A1.12 item 1 made explicit on 2026-12-05 (a value with no encoding does not
  decode).
- Question for ON8ST: when a stored set holds entries this build does not accept, does the build
  use the entries it accepts and count the others as not held, keeping the stored set unchanged
  (yes = (a))?

## Context

A1.12 item 1 validates a set as a whole when it is written. A1.12 item 2 keeps the set over
updates. So a build can meet a stored set that an earlier build accepted and it does not: an
entry with no encoding stored as opaque bytes by an earlier build (as fw 1b4b690 did), an
encoding that a later spec version tightened (a P-SEN-6 linear scale of 0), or a value that
breaks a rule against this build's board values (0119). The spec does not say whether such a
build still uses the rest of the set (P-RX-2 for reception, P-SEN-1 for the readings) or ignores
the set as a whole.

## Decision (proposed default, (a))

1. At every start the firmware checks each stored entry as `SET_CALIBRATION` would check it now
   (decoding, ranges, rules against the build's values, 0119). An entry that fails counts as not
   held; the entries that pass are used.
2. `tx` bit 4 is 1 only when every unit value of the freeze rule is held (A1.12 item 3), so a
   failing entry of the rule keeps it 0. Values that need the set and are not held are refused as
   A1.12 item 4 says.
3. The stored set is kept unchanged: nothing is erased or rewritten at start, and
   `GET_CALIBRATION` returns it as stored, so a host can read it, fix it and write it again, and an
   earlier build that accepts it can still use it.
4. Each failing entry is logged once per start with its id (A1.7).
5. A new `SET_CALIBRATION` is still validated as a whole (A1.12 item 1).

## Alternatives considered

- (b) Ignore the whole stored set when any entry fails. It keeps "one set, one measurement" and is
  simplest, but an update that tightens one rule then stops reception (P-RX-2) on every unit until
  each owner writes the set again.
- (c) Rewrite the stored set without the failing entries. It changes owner data at start, and a
  downgrade could no longer use them.

## Cost

- Spec text: A1.12 item 2 or 3 (a paragraph), A1.7 (the log entry), and one test: a stored set
  with P-RX-2 valid and a P-SEN-6 that this build refuses: DDC0 runs with P-RX-2, the P-SEN-6
  registers stay invalid, `tx` bit 4 is 0, `GET_CALIBRATION` returns the set unchanged, and the log
  names P-SEN-6.
- Firmware: the per-entry check at start, and the log entry.

## Consequences

- Spec A1.12, A1.7, Annex X3 (one T-A1 test).

## Sources

- Spec A1.12, A1.8, A1.7; decisions 0039, 0094, 0119; fw-m2's review, as relayed.
