# 0138 — A PA temperature limit T3 set at or below T1 or T2

- Status: accepted (ON8ST, 2026-12-13, (a), relayed by the openg7250 session); proposed
  2026-12-12. From fw-m3's question on `SET_CONFIG` tag 10 and
  `LIMIT_PA_TEMP`, relayed by the openg7250 session; reading by this session the same day.
- Date: 2026-12-12
- Builds on: Table A3-2 "PA temperature" (T1 `WARN`, T2 `REDUCE`, T3 `UNKEY` with inhibit, T4
  `FAULT`; P-PWR-2), A3.4 (limits never looser), Table B8-2 `LIMIT_PA_TEMP` and `LIMIT_SWR` (a
  stricter S2 lowers S1 in force), Annex M Table M-3 tag 10 (C-3), 0007 Decision 4, 0020 §10,
  0022 §73 item 5, 0094, 0107 (the hysteresis); Annex X3 T-A3-03.
- Question for ON8ST: when a host sets T3 at or below T1 or T2, may T1 and T2 in force follow it
  down, as S1 follows a stricter S2, so that the rows keep their order (yes = (a))?

Applied (2026-12-13, at acceptance): Table A3-2 "PA temperature" (T2 and T1 in force follow a
T3 at or below them; T4 unchanged; nothing stored), Table B8-2 `LIMIT_PA_TEMP` (the same clause,
no floor, a host SHOULD NOT set T3 below ambient), Annex M Table M-3 tag 10, and a T-A3-03 case.

## Context

`LIMIT_PA_TEMP` (m°C) and tag 10 (T3, 0.1 °C) accept any value stricter than the persistent T3,
down to 1 m°C or 0. The text gives no lower bound and no rule for T1 and T2 when T3 falls below
them. A T3 at or below T2 puts the `UNKEY` row before the `REDUCE` and `WARN` rows: the radio
unkeys and sets the inhibit with no fold-back first, and a T3 below room temperature inhibits
every transmission, at the start too (Table A3-2 recovery: the inhibit is set if the first
reading is at or above T3 minus hysteresis). Tag 10 is persistent, so such a radio does not
transmit until the owner raises T3 again (it can, over management: a raise back to the built-in
value is not looser than it).

For SWR the spec already keeps the order: a stricter `LIMIT_SWR` replaces S2, and "S1 in force
becomes the lower of S1 and this value" (Table B8-2). Tag 10's fw-m3 check found that tags 7
and 8, `LIMIT_TX_TIME` and `LIMIT_FWD_POWER` have no such gap.

## Decision ((a), accepted)

1. A T3 set by `LIMIT_PA_TEMP` or by tag 10 that is at or below T2 or T1 lowers them in force:
   T2 in force becomes the lower of T2 and T3, T1 in force the lower of T1 and that T2; T4 is not
   changed. The rows keep their order (`WARN` ≤ `REDUCE` ≤ `UNKEY`); at equal values the
   strongest action applies. As for S1, nothing is stored for T1 and T2: they follow the T3 in
   force.
2. No floor: a strict T3 is the owner's choice, as `LIMIT_SWR` 1000 (SWR 1.0) is. A host SHOULD
   NOT set T3 below the expected ambient temperature, since the inhibit then holds from the
   start (Table A3-2).
3. Spec text: Table B8-2 `LIMIT_PA_TEMP` and Table M-3 tag 10, one clause each, as `LIMIT_SWR`'s;
   T-A3-03 gains a case (a T3 below T2 lowers T2 and T1 in force; `LIMIT_STATUS` shows `REDUCE`
   and the unkey at T3 without a skipped row).

## Alternatives considered

- (b) Refuse a T3 at or below T2 (`BAD_VALUE`; status 48 for tag 10): keeps the order by refusal;
  a host can no longer go stricter than T2, and the refusal depends on a board value the host
  does not read directly.
- (c) A fixed floor (for example 40 °C): arbitrary without HIS-12; the order problem remains for
  a T3 between the floor and T2.
- (d) Leave it: the `UNKEY` row can come first, and the inhibit may never lift at room
  temperature; safe for the PA (it errs toward no RF) but confusing, and unlike SWR.

## Recommendation

(a). It gives the same shape ON8ST accepted for SWR (0020 §10), keeps every row in order, errs
toward less RF, and refuses nothing a host might mean.

## Cost

- Spec text: Tables B8-2 and M-3, one clause each; T-A3-03, one case.
- Firmware: T1 and T2 in force as the lower of their value and T3 (two min operations).
- tb: one case. ctl: none.

## Consequences

- Applied as above. Firmware: T1 and T2 in force as the lower of their value and the T3 in force;
  tb: the T-A3-03 case.

## Sources

- Spec Table A3-2 "PA temperature", A3.4, Table B8-2 `LIMIT_PA_TEMP` and `LIMIT_SWR`, Annex M
  Table M-3 tag 10, T-A3-03; decisions 0007, 0020 §10, 0022 §73 item 5, 0094, 0107; fw-m3's
  question relayed by the openg7250 session (2026-12-12).
