# 0092 — Closing M3

- Status: accepted (ON8ST, 2026-12-05, "accept every proposed decision as the answer sheet recommends", relayed by the openg7250 session); proposed 2026-11-30. From `analysis/m4-transmit-m3-safety-open-points.md`
  point S5, on a backlog request relayed by the openg7250 session.
- Date: 2026-11-30
- Builds on: 0007 (header: no TX before M3), 0036 (r1.0 implements TX), 0045, 0068, 0075, 0078.
- Question for ON8ST: does M3 close by your decision on the evidence below (yes = (a))?

## Context

Design note §6: M3 is "watchdog and safety, specified and tested": "host loss, takeover, reset
and every limit lead to the specified safe state, without TX hardware active". B10: "Transmit
MUST NOT be enabled in a firmware before M3 is closed: record `tx` bit 1 = 0", and "an r1.0
firmware MUST report `tx` bit 1 = 1". Nobody is named to close M3, and there is no list of
evidence. Closing M3 is therefore a condition for r1.0.

## Decision (proposed default, (a))

M3 closes by a decision of ON8ST, on this evidence:

1. On the reference model and the emulator: every T-A3 test passes, as do the safety tests of
   B5 (watchdog, takeover, session end) and the T-B10 tests that do not need a calibrated radio.
2. On the radio, with RF in the safe state and dummy loads on both antenna ports:
   - the A3.6 pin levels within 20 µs of the boot stage's first instruction (scope; 0045);
   - the unexpected-stop timing (drill F3 item 5; 0075);
   - the reset flags named correctly (P-SYS-2);
   - the counters kept over a `RESTART` and a watchdog reset (P-SYS-9, T-A3-60).
3. A list of what was not shown, for example the "stuck" sensor checks, which need RF.

From then on a build may report `tx` bit 1 = 1. Keying on the radio still waits for `tx` bit 4
(the freeze rule) and for 0093.

## Alternatives considered

- (b) M3 closes on the reference model and the emulator alone. The radio checks then move to
  the M4 gate, before the first key.

## Cost

- Bench time on the radio for item 2. Drill F3 has its own go (0076).

## Consequences

- Design note §6 (the M3 row) and B10's first paragraph name the decision. No spec behaviour
  changes.

## Sources

- Design note §6; spec A3, B5, B10, Annex P; decisions 0007, 0036, 0045, 0068, 0075, 0076, 0078;
  0093 (proposed).
