# 0103 — ATU tuned states: kept in RAM, per band and antenna

- Status: accepted (ON8ST, 2026-12-05, "accept every proposed decision as the answer sheet recommends", relayed by the openg7250 session); proposed 2026-11-30. From `analysis/m2-control-telemetry-open-points.md`
  point M2-5, on a backlog request relayed by the openg7250 session.
- Date: 2026-11-30
- Builds on: 0032 (the firmware drives the ATU), 0055 (no flash work during a session or while
  armed), 0022 §28, §38, §66 (recall, after the cycle); 0099 (proposed).
- Question for ON8ST: are tuned states kept in RAM only in r1.0, one per `tx_band` entry and
  antenna (yes = (a))? Point 5 (A3.9's ATU memory recall and T-A3-25) was added on 2026-12-01,
  after 0103 went on the list.

## Context

A3.9b item 7: a cycle that ends tuned "leaves its result stored for the TX frequency where the
ATU stores states (HIS-08), and the next key recalls it". Since 0032 the firmware drives the ATU
itself, so the firmware keeps the states. A tune runs while armed, inside a session, and 0055
forbids flash work then. P-ATU-1 lists "where tuned states are stored" as pending; the text does
not say per what a state is kept.

## Decision (proposed default, (a))

1. In r1.0 tuned states are kept in RAM only, one per pair (`tx_band` entry, antenna). They are
   lost at a reset or power-off, and the ATU is then bypassed for that pair until it is tuned again.
2. A cycle that ends tuned replaces the state of the pair for the TX frequency and antenna in use.
   A cycle that does not end tuned changes nothing (A3.9b item 7).
3. Finer segments within a band are left for later, once P-ATU-1 shows that one state per band is
   not enough.
4. Nothing is written to flash, so 0055 holds.
5. **A3.9's "ATU memory recall" under point 1** (added 2026-12-01, before acceptance, on a bench
   finding: tb/proposed 285d6ee, T-A3-25). With one state per pair, a retune inside a `tx_band`
   entry never makes the ATU recall another state. A pair changes only:
   - with the entry, which needs another RF-path state, so the TX-frequency rule of A3.9 already
     unkeys first (reason 6);
   - or with the antenna, which is refused while keyed (A3.9, "RF-path relays").
   So the "ATU memory recall" bullet has no case of its own in r1.0. It stays in A3.9, marked
   "no case of its own in this version (one state per `tx_band` entry and antenna, 0103); it
   applies again with finer segments (point 3)".
   Unkey reason 6 is **not** reserved: it remains the reason of every retune that needs an
   RF-path change (the TX-frequency rule, a retune to another `tx_band` entry within the ranges)
   and of an owner's relay change in a hang-delay gap. Reason 4 with `LIMIT_TX_FREQ` stays for a
   retune out of the transmit ranges. T-A3-25 then judges that a retune inside an entry keeps
   the key and recalls no ATU state; its "recall unkeys with reason 6" case is for finer
   segments, a named part until then.

## Alternatives considered

- (b) Keep the states in the store (A1.6), written after the session ends and while unarmed, as a
  new store item. They survive a power cycle, at the cost of flash work outside a host's control and
  a new item in Table A1-4.

## Cost

- The operator tunes again after each power-on.

## Consequences

- Spec A3.9b item 7, A3.6 ("as stored per band"), Annex P P-ATU-1 row; A3.9 "ATU memory recall"
  (point 5); T-A3-25 rewritten (point 5).
- Test on the reference model: a tune on 14 MHz, antenna 1, then a key on 7 MHz and back to
  14 MHz recalls the 14 MHz state; after a `RESTART` the ATU is bypassed on 14 MHz.

## Sources

- Spec A1.6, A3.6, A3.9b, Annex P; decisions 0022, 0032, 0055; 0099 (proposed).
