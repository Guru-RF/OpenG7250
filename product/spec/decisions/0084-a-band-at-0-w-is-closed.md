# 0084 — A band whose limit in force is 0 W is closed

- Status: accepted (ON8ST, 2026-12-05, "accept every proposed decision as the answer sheet recommends", relayed by the openg7250 session); proposed 2026-11-30. From `analysis/m4-transmit-m3-safety-open-points.md`
  point T1, on a backlog request relayed by the openg7250 session.
- Date: 2026-11-30
- Builds on: 0039 (region and transmit ranges, C-6), 0072 (C-3 lost), 0079 (50 MHz 0 W), 0022
  §1, §52 (TX frequency limit, the limit in force).
- Question for ON8ST: is a band at 0 W treated as outside the transmit ranges (yes = (a))?

## Context

A1.6 C-6 says "0 W closes a band". A1.6 "Lost" says that C-3 lost makes TX closed on every
band. 0079 says that at 50 MHz "TX there is closed as on any band at 0 W". No rule says how a
band is closed. The key conditions of A3.1a do not name the power limit. The forward-power row
of Table A3-2 acts only after a measurement: `REDUCE` within 10 ms, then `UNKEY` 200–210 ms
after `REDUCE` started. Read literally, a PTT edge on a band at 0 W keys: the T/R relay moves,
SEND switches an external amplifier, RF starts, and the transmission ends 200 ms later.

*L* (A3.4c) is 0 only through the built-in or the persistent tier: a session write of 0 to
`LIMIT_FWD_POWER` returns to the persistent value (B8.6), and neither tier changes while armed
(C-3 drops the arm; C-6 is refused with 50).

## Decision (proposed default, (a))

1. A `tx_band` entry whose forward-power limit in force *L* is 0 W is not a transmit range in
   force (A3.1a, Table A3-2 "TX frequency").
2. So, with no new code:
   - a TX request with DUC0 in that band does not key and is not latched (`TX_STATE` bit 3);
   - a retune into it while keyed unkeys first, with reason 4 and limit id `LIMIT_TX_FREQ`
     (A3.9);
   - `ATU_TUNE` there gets `NOT_KEYABLE` (A3.9b item 1).
3. The capability record still lists the band, unchanged (B4.8; constant within a session).

## Alternatives considered

- (b) A new limit id or arm-reject reason, "band closed". It is more visible to a host, but it
  adds a code for what `GET_CONFIG` tag 8 already shows (the C-3 limit of 0 W).

## Cost

- Firmware: the range check reads *L* per band as well as the edges.
- Host: none; a closed band behaves as one outside the ranges.

## Consequences

- Spec A1.6 C-6 ("0 W closes a band": a pointer to A3.1a), A3.1a (transmit ranges in force),
  Table A3-2 "TX frequency" row.
- One new test: a PTT edge on a band with a C-3 limit of 0 gives no key, with T/R and SEND
  unchanged; a retune into it while keyed unkeys with reason 4 and `LIMIT_TX_FREQ`.

## Sources

- Spec A1.6, A3.1a, A3.4c, A3.9, A3.9b, Table A3-2, B8.6; decisions 0022, 0039, 0072, 0079.
