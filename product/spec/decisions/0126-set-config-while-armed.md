# 0126 — `SET_CONFIG` while armed, with no item that disarms

- Status: accepted (ON8ST, 2026-12-06, "0126 (a)", relayed by the openg7250 session); proposed 2026-12-06. From fw-m2's review (fw writes `MAINTENANCE`),
  relayed by the openg7250 session.
- Date: 2026-12-06
- Builds on: 0055 and 0066 (flash work kept away from transmit), 0022 §61 and §73 items 1 and 18
  (management requests while armed), 0008 (C-1 to C-7); B2.3 "Flash work", A1.6, A1.9 (the list of
  what each command does while armed), T-A1-02, T-A1-30.
- Question for ON8ST: is a `SET_CONFIG` while armed or keyed that holds no item which itself drops
  the arm (no C-1 address change, no C-3, no C-7 closing a connection) refused with status 50,
  changing nothing (yes = (a))?

## Context

Two texts disagree for a `SET_CONFIG` while armed that holds, for example, only the default level
(C-2) or an allow-list that closes no connection (C-7):
- B2.3 "Flash work": flash work MUST NOT start while TX is armed or keyed; "a `SET_CONFIG` while
  armed first unkeys and disarms (A1.6), the other writes are refused with status 50". fw reads it
  so and drops the arm with `MAINTENANCE`.
- The list of commands while armed (A1.6, A1.9; 0022 §73 item 1): C-3 and a C-1 address change
  unkey and drop the arm, a C-7 closure drops it through the lost connection, and "every other
  command leaves the TX state unchanged". T-A1-02 says the same: every other request leaves
  `TX_STATE` and `TX_ARM_STATE` unchanged.

Every `SET_CONFIG` that changes something writes the store, which is flash work. So under the list's
reading the store is written while armed, against B2.3; under B2.3's reading a harmless change drops
the arm, against the list and T-A1-02.

## Decision (proposed default, (a))

1. A `SET_CONFIG` while armed or keyed that holds none of the items that drop the arm themselves
   (C-1 address or netmask change, C-3, C-7 closing the connection of the arm holder or a keying
   client) is refused with status 50 and changes nothing, like the other writes of B2.3.
2. A `SET_CONFIG` that holds such an item keeps today's order: it drops the arm as its item says,
   then writes the whole request, its other items included (so B2.3's rule holds: no flash work
   while armed).
3. B2.3's sentence reads: "a `SET_CONFIG` with an item that drops the arm first unkeys and disarms
   (A1.6), any other `SET_CONFIG` and the other writes are refused with status 50 while armed or
   keyed". The list of A1.9 and T-A1-02 name the refusal.

## Alternatives considered

- (b) B2.3 wins as written: every `SET_CONFIG` while armed unkeys and disarms (`MAINTENANCE`), then
  writes. fw's current behaviour. A change of the default level would end a transmission.
- (c) The list wins as written: such a `SET_CONFIG` writes while armed, the TX state unchanged. It
  breaks B2.3's rule that keeps flash stalls away from transmit (0055, 0066).

## Cost

- Spec text: B2.3 (the sentence), the A1.9 list (one bullet), T-A1-02 (the refusal), and one test:
  armed, a `SET_CONFIG` with only C-2 gets 50 and the arm stays; with C-2 and C-3 the arm drops
  (`MAINTENANCE`) and both are written.

Applied (2026-12-06, at acceptance): B2.3 "Flash work" (the sentence of point 3), the A1.9 list (a
bullet before "every other command", which now also covers refused commands), T-A1-02 (the refusal)
and T-A1-110 new (C-2 alone gets 50, C-7 with no closure gets 50, C-2 with C-3 drops the arm and
writes both).

Apply notes:
- fw-m2 (the arm and config path): decide "drops the arm" from the request before any write: a C-3
  item (any, changed or not), a C-1 address or netmask change, or a C-7 list that would close the
  arm holder's or a keying client's TCI connection. None of them while armed or keyed: answer 50,
  write nothing, no `MAINTENANCE`, the TX state unchanged. One of them: today's order, the arm
  drops first, then the whole request is written. Unarmed: unchanged.
- tb: T-A1-02 and T-A1-110; a model or test that expects `MAINTENANCE` for a `SET_CONFIG` with only
  C-2 (or C-7 with no closure) while armed now expects 50. The C-7 half needs level 2 (after G6).
- Firmware (fw-m2's area): `SET_CONFIG` while armed with no disarming item answers 50 in place of
  `MAINTENANCE`.

## Consequences

- Spec B2.3, A1.9, Annex X3 (T-A1-02, one new T-A1 test).

## Sources

- Spec B2.3 "Flash work", A1.6, A1.9, T-A1-02, T-A1-30; decisions 0008, 0022 §61, §73 items 1 and 18,
  0055, 0066; fw-m2's review, as relayed.
