# HIS gate review 137: spec/draft 55f4b1e6..bca3978f

Date: 2026-12-15. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The range starts at the cleared head spec/draft 55f4b1e6 (review 131), so there is no gap. It is
one commit with no merge, by on8st, and the start is an ancestor of the end. On origin,
spec/draft = bca3978f.

### spec bca3978f (network-interface.md B2.3, B10.7, Table B2-2 row 1029; CHANGELOG; editorial)

- The firmware notes of B2.3 "High Priority bursts" (port 1027) and B10.7 "DUC I&Q bursts" (port
  1029), and Table B2-2's 1029 row, now say what item 2 means: each packet is taken out of the
  socket within 2 ms of its arrival, the read itself (about 0.7 ms) included. So the time from a
  check that finds the socket empty to the end of the next read is at most 2 ms.
- Neither a read started every 2 ms, nor 2 ms between the end of one read and the next start, is
  enough.
- No MUST changes. The figures (two packets in 4 KB, 1 ms spacing, 2 ms) are those of 0054, 0141
  and 0053.

## Checks

- The 0.7 ms read time is the existing figure (0054, P-NET-1, about 17 MHz per HIS 40).
- Token scan (r67/scan.py): no hits.
- No pin, register, stock sequence, timing or value, EEPROM calibration or crystal value appears.

## Verdict

CLEARED, no findings. The cleared head is now spec/draft bca3978f. No findings are open.
