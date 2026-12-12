# 0136 — A P-PWR-1 whose forward power falls as drive rises

- Status: accepted (ON8ST, 2026-12-12, (a), relayed by the openg7250 session); proposed
  2026-12-12. From fw-m3's question on the P-PWR-1 key path, relayed by the openg7250 session;
  reading by this session the same day.
- Date: 2026-12-12
- Builds on: 0085 (the drive capped before RF at the drive P-PWR-1 maps to *L*), 0106 (the
  encodings of Table P-4), 0119 and 0120 (a set validated as a whole, a stored entry that fails
  the check counts as not held); A1.12 items 1 to 3, A3.4 rule 4, Annex P Tables P-1 and P-4;
  Annex X3 T-A1-105.
- Question for ON8ST: may `SET_CALIBRATION` refuse with status 48 a P-PWR-1 in which a band's
  forward power falls from one point to the next as drive rises (yes = (a))?

Applied (2026-12-12, at acceptance): Annex P Table P-4 P-PWR-1, the rule; A3.4 rule 4, the cap;
T-A1-105, the case.

## Context

Table P-4 encodes P-PWR-1 per band as 2 to 32 points of drive (increasing) and forward power;
power between points is linear in drive. It says nothing on the order of the powers. A3.4 rule 4
caps the drive at every key at "the drive that P-PWR-1 maps to *L*" (0085). Where power falls as
drive rises, more than one drive maps to the same power, and that drive is not one value.

fw-m3 builds the cap of such a band as 0, so nothing on that band keys above zero drive (fail
closed). The set is accepted (A1.12 item 1 finds nothing to refuse), `tx` bit 4 can be 1, and
the band is dead without a reason a host can see.

A falling segment is a measurement or entry error, or a PA past saturation, where the useful
range ends at the peak anyway.

## Decision (proposed default, (a))

1. Table P-4, P-PWR-1: within each band's points, forward power MUST NOT fall as drive rises
   (equal powers allowed: a flat top at saturation). A P-PWR-1 that breaks this does not decode:
   `SET_CALIBRATION` gets status 48 and changes nothing (A1.12 item 1), and a stored one counts as
   not held at start (A1.12 items 2, 3; 0120).
2. The cap of A3.4 rule 4 is then the highest drive whose mapped power is at or below *L*; on a
   flat top that reaches *L*, the lowest drive of that top. Spec text: one sentence there.
3. T-A1-105 gains one broken rule: a P-PWR-1 band with a falling point gets 48.
4. fw's per-band cap 0 stays as the defence for a value it cannot use, but is no longer reached
   through a set the radio accepted.

## Alternatives considered

- (b) Accept it, the band's cap 0 (fw today): fail closed, but silent; the host sees an
  accepted set and a band that never transmits.
- (c) Accept it, cap at the highest drive below the first point where power falls (the rising
  part only): usable, but a set that is likely wrong goes into the key path unflagged.
- (d) Strictly rising power (no flat top): refuses a real saturated PA's honest curve.

## Recommendation

(a). The error shows at the write, where the person who measured can correct it; the key path
needs no case for an inverse that is not one value; and a stored set from before the rule is
handled by 0120's start check, which keeps the radio unarmed (`NOT_CALIBRATED`) rather than
half-calibrated.

## Cost

- Spec text: Table P-4 P-PWR-1 one rule; A3.4 rule 4 one sentence; T-A1-105 one item.
- Firmware: one check in the P-PWR-1 decoder; the cap rule.
- tb: one case in T-A1-105. ctl: none (it reports the 48).

## Consequences

- Applied as above. fw adds the check to its P-PWR-1 decoder and keeps the cap 0 as a defence.

## Sources

- Spec A1.12 items 1 to 3, A3.4 rule 4, Annex P Tables P-1 and P-4 (P-PWR-1), T-A1-105;
  decisions 0085, 0106, 0119, 0120; fw-m3's question relayed by the openg7250 session
  (2026-12-12).
