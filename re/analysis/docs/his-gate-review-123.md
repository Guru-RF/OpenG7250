# HIS gate review 123: tb/v1.1 647625b8..4d66d3ab

Date: 2026-12-15. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The range starts at the cleared head tb 647625b8 (review 121), so there is no gap. It is one commit
with no merge, by on8st, and the start is an ancestor of the end. On origin, tb/v1.1 = 4d66d3ab.

### tb 4d66d3ab (4 files, +75 -15)

- **T-A2-09.** The row reads the log every LOG_EVERY_TURNS (4) turns during the ping-pong, and once
  at the end. read_into reads from the last sequence seen. Each entry is counted once, by sequence,
  together with the end reads. Since m3 92395a21 (review 122), the takeover entries are in the
  READ_LOG log.
- **T-B10-43.** The row reads "CW speed 70 used as 60" right after the S 70 packet, before the
  elements.
- **Why.** On emu-keys each unkey logs 8 step lines into a 64-entry READ_LOG window, so a row reads
  its own entries soon after they are made. The 8 lines are test lines of our own emu-keys image,
  and the 64-entry window is the product's log. Neither is a stock value.
- The commit names the other log-reading rows it checked. Each sees at most one unkey before its
  read.
- openg7250 reports 1387 units OK.

## Checks

- Token scan (r67/scan.py): no hits.
- No pin, register, stock sequence, timing or value, EEPROM calibration or crystal value appears.

## Verdict

CLEARED, no findings. The cleared head is now tb 4d66d3ab. No findings are open.
