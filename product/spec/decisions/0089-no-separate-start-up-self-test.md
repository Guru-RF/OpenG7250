# 0089 — No separate start-up self-test in r1.0

- Status: accepted (ON8ST, 2026-12-05, "accept every proposed decision as the answer sheet recommends", relayed by the openg7250 session); proposed 2026-11-30. From `analysis/m4-transmit-m3-safety-open-points.md`
  point S2, on a backlog request relayed by the openg7250 session.
- Date: 2026-11-30
- Builds on: 0007 Decision 5 (fault state), 0022 §5 (classes), 0066 (TX path check), 0075
  (unexpected stop).
- Question for ON8ST: does a fault found at start take the code of the check that finds it, with
  code 18 reserved (yes = (a))?

## Context

A3.5 "Entry" names "a failed start-up self-test"; Table B8-3 has code 18 `SELFTEST_FAILED`,
class 2, and code 19 `INTERNAL_ERROR`, "internal consistency error". A3.5 "Clearing" says "the
start-up self-check detects a persistent cause again". No section lists what either check
covers, so neither can be built or raised by a conformance test.

## Decision (proposed default, (a))

1. In r1.0 there is no separate self-test. A cause found at start takes the code of the check
   that finds it:
   - 16 at the first TX path check, within 100 ms of the boot stage (A3.6b);
   - 9 at the first sensor read (0090);
   - 17 for a processor watchdog reset or an unexpected stop (A3.5, A3.6).
2. Code 18 stays reserved for a later self-test. It is not raised in r1.0.
3. Code 19 is raised, as now, for flash work that fails (B2.3; 0065), and for a firmware
   consistency check that fails without stopping the firmware (a stop is A3.6 "Unexpected
   stop"). The log names the check by a short fixed code, in the form of `restart: stop <code>`
   (A3.6). (Amended 2026-11-30, before acceptance: the 0065 use was left out.)
4. "The start-up self-check" in A3.5 means these first checks.

## Alternatives considered

- (b) A closed list of start-up checks under code 18 (for example the calibration set's check
  value and the sensors at rest). It duplicates codes 9 and 16 and needs values from P-SEN-2.

## Cost

- None new; it names what the firmware already does.

## Consequences

- Spec A3.5 "Entry" and "Clearing"; Table B8-3 codes 18 and 19.
- One test: a sensor model missing at start gives code 9 at start-up, class 2, and RX goes on.

## Sources

- Spec A3.5, A3.6, A3.6b, Table B8-3; decisions 0007, 0022, 0066, 0075; 0090 (proposed).
