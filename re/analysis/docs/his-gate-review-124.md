# HIS gate review 124: fw/v2-m3 92395a21..7fe8bdb4

Date: 2026-12-15. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The range starts at the cleared head m3 92395a21 (review 122), so there is no gap. It is one commit
with no merge, by on8st, and the start is an ancestor of the end. On origin, fw/v2-m3 = 7fe8bdb4.

### m3 7fe8bdb4 (safety/src/keypath.rs, +46 -2)

- The maximum continuous TX time now counts from the key of A3.1a, where the key sequence starts
  (A3.9a item 4). Before, it counted from the end of the sequence, when the board reported keyed.
  The rule is the product's own decision 0022 §88 item 2.
- try_key_from carries key_wait_since through poll_key_wait and sets keyed_at to it. A key that
  completes at once is unchanged.
- The host test uses a 20 ms sequence and a 1000 ms limit, both test values. The commit text cites
  T-B10-40 on emu ek35, with the unkey 10051.6 ms after the key, measured on our own image.
- The sequence steps the code names (T/R, t_settle, SEND, RF delay) are the spec's A3.9a terms. No
  stock order or timing is added.

## Checks

- Token scan (r67/scan.py): no hits.
- No pin, register, stock sequence, timing or value, EEPROM calibration or crystal value appears.
- Full line g7250-fw-m3 .work/logs/rgate-lit-full7fe8bdb4.log names 7fe8bdb4. It shows 230 "test
  result: ok" lines, 0 FAILED and DONE code 0.

## Verdict

CLEARED, no findings. The cleared head is now fw/v2-m3 7fe8bdb4. No findings are open.
