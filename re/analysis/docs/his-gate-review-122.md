# HIS gate review 122: fw/v2-m3 7b918c61..92395a21

Date: 2026-12-15. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The range starts at the cleared head m3 7b918c61 (review 115), so there is no gap. It is one commit
with no merge, by on8st, and the start is an ancestor of the end. On origin, fw/v2-m3 = 92395a21.

### m3 92395a21 (p2.rs, net.rs, forbidden.rs; +43 -1)

- The A2.4 takeover entry was printed to the console only. P2 now also queues it in
  takeover_entries, a heapless Vec of up to 4 entries per pass.
- net.rs's p2_notes writes each queued entry to the log READ_LOG reads (A1.7) on every pass, with
  the console line's text: "p2: takeover: session of ... taken over by ... (N more takeovers of
  this pair since the last entry)".
- The rate of at most one entry per second per pair (A2.4) is unchanged.
- forbidden.rs pins both halves: the push in log_takeover, and the write in p2_notes on every pass.
- This is the product's own logging behaviour under A1.7 and A2.4, found by T-A2-09 on emu ek35.
  It is not a stock sequence or format.

## Checks

- Token scan (r67/scan.py): no hits.
- No pin, register, stock sequence, timing or value, EEPROM calibration or crystal value appears.
- Full line g7250-fw-m3 .work/logs/rgate-lit-full92395a21.log names 92395a21. It shows 230 "test
  result: ok" lines, 0 FAILED and DONE code 0.

## Verdict

CLEARED, no findings. The cleared head is now fw/v2-m3 92395a21. No findings are open.
