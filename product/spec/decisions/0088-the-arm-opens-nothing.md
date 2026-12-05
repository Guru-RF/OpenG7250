# 0088 — The arm opens nothing; the TX path check runs whenever unkeyed

- Status: accepted (ON8ST, 2026-12-05, "accept every proposed decision as the answer sheet recommends", relayed by the openg7250 session); proposed 2026-11-30. From `analysis/m4-transmit-m3-safety-open-points.md`
  point S1, on a backlog request relayed by the openg7250 session.
- Date: 2026-11-30
- Builds on: 0066 (TX path check), 0045 (safe state from the boot stage), 0022 §23, §73 item 9,
  §74 (relay sequence, SEND, the hang delay).
- Question for ON8ST: does the arm open no pin, so that only the key sequence opens the TX path
  (yes = (a))? Point 3 was amended on 2026-11-30, after 0088 went on the list: the check also
  pauses for the key and unkey sequences.

## Context

A3.6b checks the TX path "while TX is not armed and not keyed" and pauses "while armed or keyed
... the pins concerned are those of A3.6 that the arm opens (B10.9)". B10.9 names no pin that the
arm opens; its SEND row says "asserted only while armed and keyed". A3.9a item 4 gives the key
sequence (T/R relay and RX attenuator during TX, settle, SEND, RF delay, RF) and does not place
the PA bias (DAC channels 2, 7, 8; P-PWR-5), the PA DAC reset (PB14) or chain A's output enable
(PA10). T-A3-61 ends "armed with the TX path open, no fault". Under one reading the PA idles at
its bias, with the check off, for as long as the arm lasts, which may be hours.

## Decision (proposed default, (a))

1. The arm opens nothing. Every pin of Table A3-6b keeps its safe level while armed and
   unkeyed.
2. The pins leave their safe levels only inside the key sequence of A3.9a item 4: bias and
   chain A first, then the T/R lines and the settle, then SEND, the RF delay and RF. They
   return to their safe levels after RF is gone at the unkey.
3. The check of A3.6b runs whenever no transmission is keyed in the sense of A3.4d (the CW hang
   delay counts as keyed), armed or not. It also pauses for the key and unkey sequences of A3.9a
   item 4: from just before the first pin of Table A3-6b leaves its safe level at the key, until
   every one of them is back at its safe level after the unkey (RF gone, SEND released, the T/R
   lines back; at most `t_rf_off` + `t_settle` after the unkey). A key refused or released during
   its sequence counts the same way. (Amended 2026-11-30, before acceptance, from fw's review of
   fw-m2's prepared branch: "keyed in the sense of A3.4d" ends at the unkey, while the TX-side
   pins are still at their TX levels for the unkey tail, so every normal unkey would have raised
   `TX_PATH_NOT_BLOCKED`.)
4. The bias settle time joins the key latency, so the bound of B10.5 (`t_rf_off` + `t_settle` ≤
   98.75 ms) must hold with it (HIS-12).

## Alternatives considered

- (b) If HIS-12 gives a bias settle time too long for that bound, the arm turns on the bias alone
  (DAC channels 2, 7, 8 and PB14), and every other pin of Table A3-6b stays checked while armed
  and unkeyed.

## Cost

- Firmware: the key sequence gains the bias and chain A steps; the check reads the keyed state
  instead of the arm state.
- Key latency: the bias settle time (HIS-12).

## Consequences

- Spec A3.6b (the "while armed" sentence), A3.9a item 4, B10.9 (a row on the arm).
- T-A3-61 reworded: armed and unkeyed, a forced pin gives `TX_PATH_NOT_BLOCKED`.

## Sources

- Spec A3.6, A3.6b, A3.9a, B10.5, B10.9, Table A3-6b, Annex P P-PWR-5; [HIS] HIS 85 as the spec
  cites it; decisions 0022, 0045, 0066.
