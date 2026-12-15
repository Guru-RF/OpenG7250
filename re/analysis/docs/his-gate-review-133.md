# HIS gate review 133: fw/v2-m3 685de7c1..96080ad3

Date: 2026-12-15. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The range starts at the cleared head m3 685de7c1 (review 127), so there is no gap. It is one commit
with no merge, by on8st, and the start is an ancestor of the end. On origin, fw/v2-m3 = 96080ad3.

### m3 96080ad3 (net.rs, forbidden.rs; +43 -3)

- read_hp is now read_1027 (the old body) followed by up to HP_DUC_PER_PASS datagrams from 1029
  into the DUC FIFO. For each one, the keyed status packet goes first (B9.4), and 1027 is checked
  again after it, so at most one datagram passes between two checks of 1027 (0054).
- Every place that calls read_hp therefore reads 1029 as often as it checks 1027: management
  request, DHCP, General, late record and the pass end. That meets B10.7 "DUC I&Q bursts" (0141:
  1029 read at least every 2 ms, keyed or not). Flash work stays outside (B2.3).
- forbidden.rs pins the order, and at least 9 read_hp call sites.
- The "4 KiB" of 1027 is the product's own split (0053, Table B2-2).

## Checks

- Token scan (r67/scan.py): no hits.
- This is the product's own socket service order, from spec rules 0053, 0054, 0141, B2.3 and B9.4.
  No pin, register, stock sequence, timing or value, EEPROM calibration or crystal value appears.
- Full line g7250-fw-m3 .work/logs/rgate-lit-full96080ad3.log names 96080ad3. It shows 230 "test
  result: ok" lines, 0 FAILED and DONE code 0.

## Verdict

CLEARED, no findings. The cleared head is now fw/v2-m3 96080ad3. No findings are open.
