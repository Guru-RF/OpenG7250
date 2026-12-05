# 0107 — WARN hysteresis, inhibits at a reset, and what counts as a trip

- Status: accepted (ON8ST, 2026-12-05, "accept every proposed decision as the answer sheet recommends", relayed by the openg7250 session); proposed 2026-11-30. Three points the spec leaves open, found in a check
  of tb's reference model (tb/v1.1, `safety.rs` and `radio.rs`) relayed by the openg7250 session.
- Date: 2026-11-30
- Builds on: 0007 Decision 4 and 5 (limits, fault state), 0020 §29, 0022 §27, §32, §42 (counters,
  inhibits); 0091 (proposed).
- Question for ON8ST: are the four points fixed as below (yes = (a))? Point 4 was added, and
  point 2's supply rule amended, on 2026-11-30, after the first three went on the list.

## Context

Table A3-2 gives hysteresis for the temperature cap ("lifts below T2 minus hysteresis") and the
temperature inhibit ("lifts below T3 minus hysteresis"), but none for the T1 `WARN`. Neither A3.5
nor Table A3-2 says whether a limit inhibit (`LIMIT_INHIBIT`) survives a reset. `TRIP_COUNT` and
`LIMIT_STATUS` [31:16] count trips "with action `UNKEY` or stronger", but not whether a threshold
crossed while unkeyed, which unkeys nothing, is a trip. The reference model had to choose, and a
firmware could choose differently.

## Decision (proposed default, (a))

1. **WARN hysteresis.** The PA temperature `WARN` (T1) lifts below T1 minus the temperature
   hysteresis of P-PWR-2, the same hysteresis as T2 and T3, so that `TX_STATE` bit 1 and
   `LIMIT_STATUS` bit 3 do not flicker at T1.
2. **Inhibits at a reset.** A reset clears no inhibit by itself. Every inhibit is judged again from
   the first sensor reading after start:
   - the temperature inhibit holds while the filtered temperature is at or above T3 minus the
     hysteresis;
   - the supply inhibit is set at start if the supply is above the range (over-voltage), and,
     with 0091 (a), if it is below the lower `UNKEY` value. It lifts after the supply has been
     inside the range for 2 s, counted from that first reading. A supply under the range but at
     or above the lower `UNKEY` value sets no inhibit at start, as it sets none while running
     unkeyed. (Amended 2026-11-30, before acceptance, from the check of fw-m2's prepared branch:
     the first text set the inhibit for any supply outside the range, which a reset would have
     added rather than judged again.)

   Since the arm is dropped by any reset (Table A3-1 event 5), this only changes whether the next
   arm is refused with `INHIBITED`.
3. **What counts as a trip.** A limit trip counts in `TRIP_COUNT` and sets `LIMIT_STATUS` bit
   16 + *n* when its action takes effect:
   - `UNKEY` counts only when it ends a transmission;
   - `FAULT` counts at every fault entry it causes, keyed or not.

   A threshold crossed while unkeyed that sets an inhibit (T3, supply) is not a trip. It shows only
   in `LIMIT_INHIBIT` and `TX_STATE` bit 5.
4. **One sample over two thresholds** (amended 2026-11-30, before acceptance, from the check of
   fw-m2's limit evaluator). A sample that crosses T3 and T4 together (from below T3 to at or above
   T4) is one trip: the strongest action that takes effect, `FAULT` `PA_OVERTEMP`. `TRIP_COUNT` rises
   by 1, and `LIMIT_STATUS` bit 16 + 3 is set once. A later sample that crosses another threshold of
   the same limit is a trip of its own. fw-m2's evaluator at `83fe785` counts 2.

## Alternatives considered

- (b) No hysteresis on `WARN`; inhibits cleared by a reset; every threshold crossing counted as
  a trip, keyed or not, and one per threshold when a sample crosses two (point 4). It is simpler, but `WARN` flickers, a reset at T3 would let the next arm
  through until the next reading, and `TRIP_COUNT` would rise for an idle radio.

## Cost

- None beyond the text. The reference model already does points 1 and 3 for `UNKEY`; it needs
  point 2 and the `FAULT` part of point 3 (sent to tb as fixes).

## Consequences

- Spec Table A3-2 (PA temperature row: `WARN` recovery; supply row: the reset), A3.5 or a sentence
  under Table A3-2 (inhibits at a reset), Table B8-2 rows `TRIP_COUNT` and `LIMIT_STATUS` (when a
  trip counts).
- Tests: T-B8-13 extended (`WARN` lifts below T1 minus the hysteresis; after a `RESTART` at a
  temperature above T3 the arm gets `INHIBITED`); one new test (T3 crossed while unkeyed:
  `LIMIT_INHIBIT` bit 3 set, `TRIP_COUNT` unchanged; T4 while unkeyed: `TRIP_COUNT` +1).

## Sources

- Spec A3.5, Table A3-1, Table A3-2, Table B8-2; decisions 0007, 0020, 0022; 0091
  (proposed).
