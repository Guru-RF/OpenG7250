# 0116 — The RF-gone bound in P-RF-3's threshold mode

- Status: accepted (ON8ST, 2026-12-05, "accept (a), a measured t_rf_off in the threshold mode too", relayed by the openg7250 session); proposed 2026-12-05. From a firmware question (fw/v2-m1 c50f80c,
  `safety::relays`), relayed by the openg7250 session.
- Date: 2026-12-05
- Builds on: 0022 §23, §33, §37, §57, §68 (the relay sequence, the bounded wait, the latency bound,
  `t_reset_wait`); 0106 (P-RF-3's encoding).
- Question for ON8ST: in P-RF-3's threshold mode, does P-RF-3 also carry a measured bound on the
  time RF takes to fall below `P_rf_off`, used as `t_rf_off` in A3.9a item 3's bound and in the
  98.75 ms check (yes = (a))?

## Context

P-RF-3 gives the RF-gone guard in one of two modes: a forward-power threshold `P_rf_off`, or a
guard time `t_rf_off`. Its encoding (Table P-1, from 0106) sets the field that the mode does not
use to 0.

Two rules use `t_rf_off` in both modes:
- A3.9a item 3 bounds the wait of a TX request by `t_rf_off` + `t_settle` from the edge.
- `t_rf_off` + `t_settle` ≤ 98.75 ms (P-RF-3; B10.5), so that the DUC underrun time fits between
  the key latency + 1.25 ms and 100 ms.

In the threshold mode, RF is gone when forward power is below `P_rf_off`. How long that takes is
a property of the PA and the detector. Nothing in the text bounds it, except the fault bound
`t_reset_wait` = 2 s of item 1a. fw reads `t_rf_off` as 0 there, so the bound is `t_settle`
alone. That is safe: a smaller bound only refuses more waiting requests, and keying still waits
for RF gone. But a re-key edge that arrives while RF is still decaying is then always refused.
Reading the bound as 2 s instead would break the 98.75 ms latency bound.

## Decision (proposed default, (a))

1. In the threshold mode, P-RF-3 also gives `t_rf_off` as the longest time measured on the
   radio for forward power to fall below `P_rf_off` after an unkey at the band maximum, with the
   margin of the measurement protocols. The encoding's `t_rf_off` field then holds that value in
   both modes. Only `P_rf_off` stays 0 in the guard-time mode.
2. In the threshold mode RF still counts as gone only when forward power is below `P_rf_off`.
   `t_rf_off` bounds the wait of A3.9a item 3 and enters the 98.75 ms check; it does not replace
   the threshold. Item 1a's `t_reset_wait` and its fault stay as they are.
3. Until P-RF-3 is set, transmit is disabled (freeze rule), so no bound applies.

## Alternatives considered

- (b) fw's reading: in the threshold mode `t_rf_off` is 0, and the bound is `t_settle` alone.
  Simple and safe, but every re-key during the RF decay is refused, and the 98.75 ms check says
  nothing about the decay.
- (c) `t_reset_wait` (2 s) as the bound in the threshold mode. It breaks the latency bound of
  B10.5, so it is not recommended.

## Cost

- One measured value more for P-RF-3 in the threshold mode, from the same scope work as protocol
  4 step 3 (the decay after an unkey).
- Firmware: use the encoded `t_rf_off` in item 3's bound in both modes.

## Consequences

- Spec Table P-1 P-RF-3 rows (the parameter and its encoding: `t_rf_off` used in both modes), and
  A3.9a item 3 (a sentence: in the threshold mode, `t_rf_off` is P-RF-3's measured decay bound).
- `analysis/measurement-protocols.md` protocol 4 gives the decay measurement for P-RF-3.
- Tests: T-A3-19 (no relay before RF gone) and the bounded-wait tests of A3.9a (T-A3-29, -30,
  -35) run with a simulated P-RF-3 in each mode.

## Sources

- Spec A3.9a items 1, 1a and 3; B10.5; Table P-1 (P-RF-3); decisions 0022 §23, §57, §68, 0106; the
  firmware question (fw/v2-m1 c50f80c), as relayed.
