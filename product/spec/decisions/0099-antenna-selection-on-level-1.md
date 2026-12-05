# 0099 — Antenna selection on level 1 (ANT_SELECT)

- Status: accepted (ON8ST, 2026-12-05, "accept every proposed decision as the answer sheet recommends", relayed by the openg7250 session); proposed 2026-11-30. From `analysis/m2-control-telemetry-open-points.md`
  point M2-1, on a backlog request relayed by the openg7250 session.
- Date: 2026-11-30
- Builds on: 0005 option D (Alex words ignored), 0006 (`ANT_STATE`), 0020 §3, §11 (register
  groups, write answers), 0022 §2, §74, §78 (RF-path changes while keyed; RX-side settings kept
  for the same host); Annex P P-ANT-1.
- Question for ON8ST: is the register `ANT_SELECT` 0x0501 added as below (yes = (a))?

## Context

On level 1 nothing selects an antenna. The Alex words are ignored (Table B7-2), Table B8-2 has
only `ANT_STATE` (RO), and B8.3 reserves the antenna registers "until the HIS answers". M2 asks
that antenna control work (design note §6). P-ANT-1 (antenna latch bits, default antenna) is the
hardware answer the register waits for.

## Decision (proposed default, (a))

1. New register `ANT_SELECT` 0x0501, W, owner: the connector to use, 1 to record `antennas`
   [7:0]; other values `BAD_VALUE`. The answer carries the value in force; `ANT_STATE` follows
   when the latch has been written.
2. Until P-ANT-1 is set, a write gets `READ_ONLY` (as `G7250_ANT` on TCI), the answer carries 0,
   and record `antennas` bit 8 = 0. Once it is set, bit 8 = 1 from the next session on (B4.7).
3. The antenna is an RF-path relay of A3.9: a write while keyed is refused with `KEYED`; one that
   arrives in a gap between CW elements ends the hang delay and is applied after the sequence of
   A3.9a item 4 (`TX_STATE` unkey reason 6), answered once applied; at a key the bounded wait of
   A3.9a item 3 covers it.
4. It is an RX-side setting for A3.6: kept at a stop, a watchdog standby, a link loss and a restart
   by the same host (B5.4); the default antenna of P-ANT-1 at power-on and when another host
   starts the next session (B5.2); kept at a takeover for the new owner (A2.4).

## Alternatives considered

- (b) Read the antenna bits of the Alex 0 word. 0005 option D rejected the Alex words because
  their meaning is not identical on this front end.

## Cost

- Firmware: one register in group 5; the latch path already exists for P-ANT-1.
- Host: AetherSDR's G7250 backend writes `ANT_SELECT` instead of Alex bits.

## Consequences

- Spec Table B8-2 (new row), B8.3 (antenna no longer reserved), B4.8 `antennas` bit 8, Annex P
  P-ANT-1 row, A3.9 (the register named among owner's changes).
- Tests: before P-ANT-1, `ANT_SELECT` = 2 gets `READ_ONLY` and 0; with a simulated P-ANT-1,
  `ANT_SELECT` = 2 gives `ANT_STATE` 2; while keyed it gets `KEYED`; after a stop and a restart by
  the same host the antenna is kept, after a session by another host it is the default.

## Sources

- Spec A2.4, A3.6, A3.9, A3.9a, B4.8, B5.2, B5.4, B8.3, Table B7-2, Table B8-2, Annex P;
  design note §6; decisions 0005, 0006, 0020, 0022.
