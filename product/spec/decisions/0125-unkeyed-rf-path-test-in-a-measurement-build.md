# 0125 — The unkeyed RF-path test of a measurement build

- Status: accepted (ON8ST, 2026-12-06, "0125 (a)", relayed by the openg7250 session); proposed 2026-12-06. From ctl's question on protocol 0.7 (how the
  measurement build makes the unkeyed writes), relayed to this session directly, copy to the
  openg7250 session.
- Date: 2026-12-06
- Builds on: 0105 (measurement build), 0123 (provisional RF-path values from the unkeyed checks),
  0088 (the arm opens nothing), A3.1b, A3.6, Table A3-6b (safe levels while unkeyed), Table A1-2 (management
  commands), A1.10 (authentication); [HIS] HIS 85 (chain A bits 0–6 filters, bit 7 T/R; PA10 output
  enable; T/R lines PF4, PF6, PC7, PH11; PB14 holds the PA DAC at VrefL);
  `analysis/measurement-protocols.md` 0.7.
- Question for ON8ST: does a measurement build offer an authenticated management command that sets
  chain A and the T/R lines unkeyed, with the PA DAC held in reset and strict limits, so that the
  checks of protocol 0.7 can run (yes = (a))?

Applied with two details the proposal left open or got wrong (2026-12-06, at acceptance): a payload
of the wrong length gets 17 (malformed, Table A1-3), as `SET_MEASUREMENT_FLAG` does, and 48 is for a
T/R state other than 0 or 1; the TX path check (A3.6b, Table A3-6b) judges PB14 and the bias DAC
during the test state, not the T/R lines and PA10 it sets. Code 0x0071; reply uptime u64, µs.

## Context

0123 makes a measurement build key only after the unkeyed RF-path checks of protocol 0.7: the TX
filter bit per band (a relay click, then a generator sweep through the filter) and the relay settle
times (a scope over band changes and over the RX and TX states). Those checks need chain A written
with its output enable (PA10) active and the T/R lines at their transmit levels, while nothing is
keyed.

A3.1b and Table A3-6b forbid exactly that while unkeyed in every build: the outputs of Table A3-6b
stay at their safe levels, PA10 included. A key needs the RF path ready, which needs 0.7's values.
So no build can run 0.7 today, and 0123 cannot take effect.

The writes are safe only with no drive and no bias: the PA DAC held in reset (PB14 low forces all
outputs to VrefL, HIS 85, VERIFIED), no DUC I&Q, dummy loads on both ports, nothing on the rear
connectors (one T/R line is likely SEND, HIS 85).

## Decision (proposed default, (a))

1. A measurement build, and only a measurement build, offers one more management command,
   `RF_PATH_TEST` (code assigned when applied), authenticated (A1.10). A release build answers it
   with status 16 (unknown command), as for `SET_MEASUREMENT_FLAG`.
2. Its payload sets one test state: a chain A frame (u8, bits 0–7) and a T/R state (u8: 0 receive
   levels, 1 transmit levels of HIS 85). The radio latches the frame with PA10 enabled and sets the
   T/R lines, holds PB14 low (PA DAC at VrefL: drive and bias 0) for the whole test, and replies with
   the uptime in µs at which the outputs changed, for the scope's trigger.
3. Refused with 57 while a P2 session runs, with 50 while armed or keyed, with 58 during an update,
   and with 48 while the measurement flag is set (the test and the flag never overlap). A payload
   other than the two bytes gets 48.
4. The test state ends, and every output returns to its safe level of Table A3-6b (PB14 released only
   after), on a command with T/R state 0 and frame 0, 2 s after the last `RF_PATH_TEST`, at any session
   start, fault entry, reset, or a management request other than `RF_PATH_TEST` and the reads. Each
   test state is logged with its frame, T/R state and source (A1.7).
5. Protocol 0.7 runs with it: one command per bit (filter check), and pairs of commands for each
   band change and for receive to transmit and back (settle check). The bench conditions of 0.2
   apply, with nothing connected to the rear SEND, TUNER and ALC contacts.

## Alternatives considered

- (b) A fixed sequence built into the measurement build: one command starts it, and the build steps
  each bit 0–6 and the receive and transmit states with fixed dwell times while the bench observes.
  Less freedom for a host, same exposure; the sweep of each filter needs a dwell long enough for a
  generator sweep, which a fixed sequence must guess.
- (c) Measure on the factory firmware instead: a scope on the relay lines while it changes band. It
  gives settle times only for what the factory firmware switches unkeyed, likely not the TX filter
  or the T/R relay, and no bit mapping. Not enough for 0123.

## Cost

- Spec text: Annex P "Measurement build" (the test state), Table A1-2 (the command, measurement build
  only), Table A3-6b note (the exception, measurement build only), A1.7 (the log entry);
  `analysis/measurement-protocols.md` 0.7 (the command per step).
- Firmware: the command in the measurement build only; the 2 s auto-return; PB14 held.
- ctl: the command in its 0.7 tool (it asked for one).
- No release-build change and no test text change.

## Consequences

- Spec Annex P, Table A1-2, Table A3-6b, A1.7; `analysis/measurement-protocols.md` 0.7.

## Sources

- Spec A3.1b, A3.6, Table A3-6b, Table A1-2, A1.7, A1.10, Annex P "Measurement build"; [HIS] HIS 85;
  decisions 0088, 0105, 0123; ctl's question of 2026-12-06.
