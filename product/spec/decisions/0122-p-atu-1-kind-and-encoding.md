# 0122 — P-ATU-1: board value, or a unit value with an encoding

- Status: accepted (ON8ST, 2026-12-06, "0122 (b)", relayed by the openg7250 session); proposed 2026-12-05. From `analysis/m4-test-needs.md` (PLAN 24) and tb's
  point 7 on unencoded values, on a request relayed by the openg7250 session.
- Date: 2026-12-05
- Builds on: 0032 (the ATU until P-ATU-1), 0035 (freeze rule), 0094 (b) (unit and board values),
  0100, 0103 (ATU mode, tuned states in RAM), 0106 (encodings), 0119, 0120; A1.12 items 1 and 3;
  Table P-1 P-ATU-1; [HIS] HIS 85 (ATU latches).
- Question for ON8ST: is P-ATU-1 a board value, built into the firmware like P-ANT-1 and the other
  latch and relay facts, so that it needs no set encoding (yes = (b), recommended); or a unit value
  with an encoding fixed now (a)?

## Context

P-ATU-1 holds the ATU latch meanings and safe values, the tune power of the ATU profile, the
tune-time margin, and where tuned states are stored (Table P-1). It is in the freeze rule: the RF
path in transmit is known only once the ATU and antenna latches have known safe values (Annex P;
[HIS] HIS 85: no safe latch value is known, the strobes PD13, PG2, PG5 are held inactive).

0094 point 2 lists P-ATU-1 among the unit values, which go into the calibration set. But Table P-4
gives it no encoding ("not proposed now": its form waits on HIS-08). Since 2026-12-05 a value with
no encoding does not decode (A1.12 item 1), and a stored set is judged per entry (0120). So no set
can ever hold P-ATU-1, `tx` bit 4 (A1.12 item 3) can never be 1, and no release build can arm,
on the emulator or on the radio, whatever else is measured (`analysis/m4-test-needs.md` section 1).

P-ANT-1, the antenna bits of the same PD13 latch, is a board value (0094 point 6), as are P-RF-1
and P-RF-4 to -5, the other relay and latch facts. Tuned states are not calibration data: 0103 keeps
them in RAM, per band and antenna, since power-on.

## Decision (proposed default, (b), recommended)

1. P-ATU-1 is a **board** value (0094 point 6 gains it; point 2 drops it): the latch meanings and
   safe values, the tune power of the ATU profile and the tune-time margin are design facts of the
   board, fixed in Table P-1 by a spec change once HIS-08's meanings are confirmed on the radio
   (unkeyed relay clicks per bit, then a tune cycle under the measurement build), and built into
   the firmware. They are never data of a set.
2. "Where tuned states are stored" leaves P-ATU-1: 0103 answers it (RAM, since power-on).
3. A set entry P-ATU-1 is refused with 48 as a board id (A1.12 item 1), as for P-ANT-1.
4. `tx` bit 4 then needs P-ATU-1 held by the build (A1.12 item 3; 0094 point 4), like the other
   board values. Until the build holds it the ATU stays bypassed with latches unwritten and
   `ATU_STATE` 5 (0032), and TX stays locked, as today.
5. If the measurements show the tune power differs per unit, a later decision splits that one
   field into a unit value with its own encoding.

## Alternatives considered

- (a) Keep P-ATU-1 a unit value and fix its encoding now, with a form the HIS-08 meanings fill
  later (as P-SEN-6): for each latch PD13, PG2, PG5 a safe value (u8) and a bypass value (u8), the
  bit meanings as a table (bit, role), the tune power (u32, mW) and the tune-time margin (u32, ms).
  It keeps 0094 point 2 as it is, but it puts board design facts into each unit's set, where an
  owner can write them, and the form may not fit what HIS-08 finds.
- (c) Take P-ATU-1 out of the freeze rule, TX allowed with the ATU bypassed. Not safe: with no
  known safe latch value the RF path in transmit is not known (Annex P; HIS 85).

## Cost

- (b): Table P-1 P-ATU-1 (kind board; the "where stored" clause to 0103), Table P-4's "not proposed
  now" list (P-ATU-1 no longer needs an encoding), 0094 points 2 and 6 noted, A1.12 needs no text
  change. Tests: T-A3-67, T-B8-23 and the ATU T-B10 tests keep "a simulated P-ATU-1", now a
  simulated build value on the model (tb's model already holds it that way). fw: P-ATU-1 joins the
  build's board values (`BUILD_P_*`).
- (a): a Table P-4 row now and a likely rewrite after HIS-08; fw decodes it; tb encodes it.

## Consequences

- Spec Table P-1, Table P-4 (the "not proposed now" paragraph), Annex X3 where a test names a
  simulated P-ATU-1 set entry.
- M4: the release build can unlock TX once every board value is built in and every unit value is in
  the set; P-ATU-1 no longer blocks that by construction.

## Sources

- Spec Table P-1 (P-ATU-1, P-ANT-1), Table P-4, Annex P freeze rule, A1.12, A3.9b; [HIS] HIS 85
  (ATU latches, antennas); decisions 0032, 0094, 0100, 0103, 0106, 0119, 0120;
  `analysis/m4-test-needs.md`.
