# HIS gate review 114: tb/v1.1 34d08794..4ee3f3b1

Date: 2026-12-14. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The range starts at the cleared head tb 34d08794 (review 113), so there is no gap. It is one commit
with no merge, by on8st, and the start is an ancestor of the end. On origin, tb/v1.1 = 4ee3f3b1.

### tb 4ee3f3b1 (3 files, +93 -11)

- T-A1-25 keeps the P2 session alive through the region change's request. KeptAlive sends a High
  Priority packet every 100 ms, with the state last sent. It runs through the reads, the request
  with its resends, the judgement and the read-back.
- KeptAlive now records the longest gap between its keepalives (max_gap, gap_now).
- If no keepalive was sent, or the longest gap reached SESSION_GAP_S, 57 is not judged. The row is
  then a part with no pass. SESSION_GAP_S is 0.5 s of host time, divided by time.scale. It is a tb
  budget, set against the 1 s P2 watchdog that the product's spec gives and tb already used.
- The commit text cites emu's ek30 log of the product's own fw-m3 image. Its DHCP and management
  port timings belong to our image, not to stock.
- New unit tests in test_relabel_a1_24_25.py. openg7250 reports 1347 units OK.

## Checks

- Token scan (r67/scan.py): no hits.
- No pin, register, stock sequence, timing or value, EEPROM calibration or crystal value appears.

## Verdict

CLEARED, no findings. The cleared head is now tb 4ee3f3b1. No findings are open.
