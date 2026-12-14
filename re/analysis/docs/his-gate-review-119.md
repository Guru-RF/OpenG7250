# HIS gate review 119: tb/v1.1 7cf75fbe..3a24eb2f, spec/draft 1c0bbb85..3354b2c4

Date: 2026-12-14. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Ranges

Both ranges start at their cleared heads, so there is no gap: tb 7cf75fbe (review 118) and spec
1c0bbb85 (review 112). Each is one commit with no merge, by on8st, and each start is an ancestor of
its end. On origin, tb/v1.1 = 3a24eb2f and spec/draft = 3354b2c4.

### spec 3354b2c4 (network-interface.md T-A3-70 row, CHANGELOG; editorial, no decision)

T-A3-70 now reads A3.1b as follows:

- Unkeyed, the RX band-pass segment (chain B) follows DDC0 once P-RF-1 maps the receive
  frequencies. Before that, the receive state is the one the P-RF-1 row gives.
- The chain A low-pass relays do not move while unkeyed where chain A's output enable is held at
  its safe level. They are set at the key.
- The keyed part is unchanged.

Traceability, checked against the spec at 1c0bbb85:

- A3.1b already says that the outputs of Table A3-6b stay safe while unkeyed, PA10 (chain A's
  output enable) included. Otherwise the filter is set at the key, in A3.9a item 4.
- The P-RF-1 row already says it maps the RX band-pass segment per receive frequency (SPI1 chains
  A and B, HIS 85; HIS-07).
- Chains A and B, PA10 and Table A3-6b are HIS 85 terms that the spec already holds.

So the row derives from existing rules. It adds no hardware fact and no stock behaviour.

### tb 3a24eb2f (t_a2.py, one unit file, +53 -1)

- T-A2-09 reads IDENTIFY's uptime before and after the turns. takeover_lines joins the entries
  READ_LOG gives from the baseline sequence with those of the whole log whose uptime lies in that
  window. Each entry is counted once, by sequence.
- Where the two reads differ, the row notes the difference, with read_log's stall text.
- The quoted log text "p2: takeover: ..." is our own firmware's log line (emu ek32 on
  5a33f2a7-emu-keys), not stock. The addresses in the unit test are link-local test values.
- openg7250 reports 1353 units OK.

## Checks

- Token scan (r67/scan.py): no hits in either diff.
- No pin, register, stock sequence, timing or value, EEPROM calibration or crystal value is
  introduced.

## Verdict

CLEARED, no findings. The cleared heads are now tb 3a24eb2f and spec/draft 3354b2c4. No findings
are open.
