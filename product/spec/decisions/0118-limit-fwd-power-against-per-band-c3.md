# 0118 — `LIMIT_FWD_POWER` against a persistent limit per band

- Status: accepted (ON8ST, 2026-12-05, "0118 (a)", relayed by the openg7250 session); proposed 2026-12-05. From a firmware question (fw-m2, M2/M3 gap list),
  relayed by the openg7250 session.
- Date: 2026-12-05
- Builds on: 0007 Decision 4 (tiers), 0008 C-3, 0022 §6, §31, §52; 0079 (the 50 MHz limit);
  A3.4 rules 1 and 2; B8.4; Table B8-2 `LIMIT_FWD_POWER`.
- Question for ON8ST: is a `LIMIT_FWD_POWER` write checked against the loosest of the per-band
  persistent power limits, with the limit in force still taken per band (yes = (a))?

## Context

A3.4 rule 1 has three tiers per limit: built-in, persistent (C-3) and session (`LIMIT_<name>`).
Rule 2: a session write MUST be accepted only if it is equal to or stricter than the persistent
value, else `LOOSER_LIMIT`. For forward power the persistent tier is per band (C-3 "power limit
per band", A1.6), and so is the built-in one (100 W PEP; 50 MHz 0 W until P-PWR-2, 0079), but
`LIMIT_FWD_POWER` is one value for all bands (Table B8-2). Rule 2 does not say which band's
persistent value a write is checked against, nor which band's value the answer echoes (B8.4,
T-A3-03, T-B8-20).

The limit in force is the strictest of the three per band (A3.4 "One mapping for every limit in
force"), so safety does not depend on the answer: whichever check is chosen, no band transmits
above its own persistent or built-in value. The choice only decides which writes get
`LOOSER_LIMIT` and what the answer shows. fw-m2 checks against the built-in value for now.

Checking against the strictest band does not work: while 50 MHz is at 0 W (0079), every write
above 0 would be looser there and refused, so `LIMIT_FWD_POWER` could not be used at all.

## Decision (proposed default, (a))

1. A `LIMIT_FWD_POWER` write is looser, and rejected with `LOOSER_LIMIT`, only when it is above
   the loosest persistent power limit of any band (the highest per-band value of C-3, each band's
   value at most its built-in one). A write at or below it is accepted.
2. The limit in force stays per band: the strictest of the band's built-in value, its persistent
   value and the session value (A3.4 rule 1, unchanged). A session value above a band's persistent
   value does not act on that band.
3. The answer to a write, and the echo of B8.4, carry the limit in force for the band of DUC0's
   frequency when it lies in a TX range; otherwise the session value in force (after a write of
   0, the loosest persistent value of point 1).
4. Rule 1's "each tier at least as strict as the one above it" holds per band through point 2.
   Rule 2 for forward power reads as point 1.

## Alternatives considered

- (b) Check against the persistent value of the band of DUC0's frequency at the write. A value
  accepted on one band can be looser on the next after a retune; the answer and the check change
  with the frequency.
- (c) Check against the built-in value only (fw-m2's interim). Simple, but a persistent value
  tightened on every band no longer bounds the session write, against rule 2.

## Cost

- Spec text: A3.4 rule 2 (a sentence for forward power), Table B8-2 `LIMIT_FWD_POWER`, T-A3-03
  and T-B8-20 (which band the answer shows), and one test: with C-3 at 50 W on 14 MHz and 100 W
  elsewhere, a write of 80 000 mW is accepted and on 14 MHz the limit in force is 50 W; a write of
  120 000 mW gets `LOOSER_LIMIT`.
- Firmware (fw-m2): the check against the highest per-band persistent value, and the answer.

## Consequences

- Spec A3.4 rule 2, Table B8-2, Annex X3 (T-A3-03, T-B8-20, one new test).
- Hosts: a write that is looser on some band but not on all is accepted; the band's own limit
  still acts.

## Sources

- Spec A3.4 rules 1 and 2, "One mapping for every limit in force", A1.6 C-3, B8.4, Table B8-2;
  T-A3-03, T-B8-20; decisions 0007, 0008, 0022 §6, §31, §52, 0079; the question from fw-m2, as
  relayed.
