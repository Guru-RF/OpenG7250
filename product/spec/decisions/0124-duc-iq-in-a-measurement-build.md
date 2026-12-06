# 0124 — DUC I&Q in a measurement build

- Status: accepted (ON8ST, 2026-12-06, "0124 (a)", relayed by the openg7250 session); proposed 2026-12-06. From fw's answer on P-TIM-2 in the measurement build
  (fw/v2-m1, `safety::tx` PROVISIONAL, `p2.rs` duc_iq, `duc_fifo.rs`), asked at the openg7250
  session's request.
- Date: 2026-12-06
- Builds on: 0105 (measurement build), 0112, 0113 (the I&Q feed on the radio day), 0123 (its
  RF-path values), 0039 (`duc_not_tx`); B10.5 (underrun bounds), B10.7, Table P-1 P-TIM-2;
  `analysis/measurement-protocols.md` 0.1 steps 4 and 5, 2.4, 4, 6.1.
- Question for ON8ST: in a measurement build with the flag set, is DUC I&Q from the owner accepted
  as if `tx` bit 4 were 1, with provisional P-TIM-2 values (underrun time the `KEYED_TIMEOUT` in
  force, FIFO capacity while keyed the unkeyed depth), so that the protocols' keyed steps with DUC
  I&Q can run (yes = (a))?

## Context

B10.7: while record `tx` bit 1 or bit 4 is 0, DUC I&Q from the owner MUST be discarded whole and
counted (`duc_not_tx`), and `STREAM_STATUS` DUC0 reads not running with reason 14. A measurement
build keeps `tx` bit 4 at 0 under its flag (A1.12 item 3; 0105): the flag opens the arm, not the
DUC. So under the flag a PTT key with DUC I&Q keys, gets no samples, and unkeys by underrun after
the underrun time. CWX keying works, because the keyer forms the RF.

The measurement protocols need DUC I&Q under the flag:
- P-PWR-5 bias (6.1) and the P-SEN-3 leakage (4) run keyed with all-zero DUC samples, for up to
  10 s at full drive (0.1 steps 4 and 5); 0113 has each test that holds PTT declare its feed;
- the P-SEN-1 detector kind (2.4) keys a two-tone signal sent as DUC I&Q.
CWX cannot replace them: a key-down held over 1 s unkeys with reason 9 (B10.5a), and a keyer forms
no two-tone.

fw also reports the provisional P-TIM-2 its measurement build runs with: underrun time 500 ms,
judged as the lower of it and the `KEYED_TIMEOUT` in force (so 100 to 500 ms, within B10.5's
bounds: at least the key latency + 1.25 ms, at most `KEYED_TIMEOUT`); FIFO capacity while keyed
the unkeyed depth, 4800 samples (20 packets, 25 ms at 192 ksps). Annex P names no provisional
P-TIM-2.

## Decision (proposed default, (a))

1. In a measurement build, while the measurement flag is set, B10.7 treats the flag as `tx` bit 4
   for DUC I&Q from the owner: it is accepted under every other rule of B10.6 and B10.7, and
   `STREAM_STATUS` DUC0 reads running when enabled. Record `tx` bit 4 stays 0 (0105).
2. Everything the flag caps still applies to what the I&Q produces: the forward-power cap, the
   drive cap, the provisional limits, and the closed loop of Table A3-2 as backstop.
3. Provisional P-TIM-2 of a measurement build, until P-TIM-2 is set: underrun time the
   `KEYED_TIMEOUT` in force (100 to 500 ms, within B10.5's bounds); FIFO capacity while keyed the
   unkeyed depth of B10.7, 4800 samples.
4. When the flag clears (at a reset, session end, fault entry, or by command), DUC I&Q is discarded
   again as B10.7 says, and the DUC FIFO is emptied.
5. A release build is unchanged: it has no flag, and B10.7 applies as written.

## Alternatives considered

- (b) A measurement build is CW only: DUC I&Q stays discarded under the flag. Then the keyed steps
  with zero DUC samples (6.1, 4) cannot hold a key over 1 s, and the two-tone step (2.4) cannot
  run, so the detector kind comes from the HIS only and the bias and leakage steps need another
  method. Not recommended.

## Cost

- Spec text: Annex P "Measurement build" (a sentence on DUC I&Q and the provisional P-TIM-2), B10.7
  (a clause naming the measurement build), Table P-1 P-TIM-2 (a note).
- Firmware: `p2.rs` duc_iq accepts under the flag in the measurement build only; the provisional
  P-TIM-2 values fw already uses are named.
- No test text changes: the measurement build is not a release; fw's host tests cover it.

## Consequences

- Spec Annex P, B10.7, Table P-1; `analysis/m4-test-needs.md` section 6 (T-B10-11, -24 and -32 can
  join the measurement-build route).

## Sources

- Spec B10.5, B10.5a, B10.7, A1.12, Annex P "Measurement build", Table P-1 P-TIM-2; decisions 0039,
  0105, 0113, 0123; `analysis/measurement-protocols.md`; fw's answer of 2026-12-06, as reported.
