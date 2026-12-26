# 0132 — A bound on stopping the streams

- Status: accepted (ON8ST, 2026-12-09, "akkoord met al je voorstellen": (a), relayed by the
  openg7250 session); proposed 2026-12-08. From tb's question on T-B6-14, relayed by the
  openg7250 session; reading by this session the same day.
- Date: 2026-12-08
- Builds on: B5.4 (a stop ends the session and stops all outgoing streams), B5.6 (the watchdog's
  standby), B2.7 (the counters reset at a stop), Annex X3 T-B6-14, T-B5-08, T-B5-01, T-B5-10;
  [P2] High Priority packet byte 4 ("Run").
- Question for ON8ST: may the spec bound the stop of the outgoing streams at 100 ms from the
  stop's receipt (yes = (a))?

Applied (2026-12-09, at acceptance, 6a4617f): B5.4 "Bound on the stop"; T-B6-14 and T-B5-08.

## Context

T-B6-14 says clearing the run bit "stops all streams within a defined time" (B6). B5.4 says the
G7250 MUST stop all outgoing streams on a stop, and names no time; nor does B6 or [P2]. The
test therefore has no bound to judge, and tb's bench uses a grace of 250 ms. A packet already
handed to the CH394 when the stop arrives still leaves, and a wideband frame may be partly sent;
neither is a fault, but without a bound "stops" cannot be told from "stops later".

The streams' own periods are short: a DDC0 packet holds 238 samples (B6.4), about 5 ms at 48 ksps; a
wideband frame comes every 50 ms at the default (`wb_format`, B4.8); status and register pushes
follow events. B5.6 bounds the standby after the last C&C within 1100 ms (T-B5-10), which
includes the one-second watchdog itself.

## Decision ((a), accepted 2026-12-09)

1. B5.4 gains: the G7250 MUST send no packet of an outgoing stream (DDC0, wideband, microphone,
   High Priority status, register pushes on port 7250 to the owner's destination) later than
   100 ms after the stop is received. Discovery replies and the management channel are not
   streams and go on (B3.1, A1). The same bound applies from the moment the watchdog's standby
   begins (B5.6) and at every other session end that stops the streams.
2. The unkey and the arm drop of B5.4 are not bound by this: they follow A3.9a (RF gone, its
   bound `t_reset_wait`).
3. T-B6-14's text names the bound: no stream packet later than 100 ms after the stop; T-B5-08
   points to it.

Note (2026-12-10, fw-m4's reading): the A2.4 packets to an old owner after a takeover (the three
copies of the last `TX_ARM_STATE` and the repeated `TAKEOVER` notice, up to 5 s) are not
"register pushes to the owner's destination": they go to a host that is no longer the owner, and
A2.4 requires them. The 100 ms bound does not cut them short.

## Alternatives considered

- (b) 250 ms, the bench's grace: looser than any stream needs.
- (c) 10 ms, about two DDC0 packets: tight while a wideband frame is being sent, and close to
  the CH394's own buffer time at the highest rate.
- (d) No bound: T-B6-14 judges only that the streams stop, after a grace the bench chooses.

## Cost

- Spec text: B5.4 one sentence; T-B6-14's text; T-B5-08 a pointer.
- Firmware: none expected, if the streams stop at the next packet boundary.
- tb: the grace replaced by the bound.

## Consequences

- Applied as above. The bench's 250 ms grace is replaced by the 100 ms bound.

## Sources

- Spec B5.4, B5.6, B2.7, B4.8 (`wb_format`), B6; Annex X3 T-B6-14, T-B5-01, T-B5-08, T-B5-10;
  [P2] High Priority packet byte 4; tb's question relayed by the openg7250 session (2026-12-08).
