# HIS gate review 115: fw/v2-m3 50216ddf..7b918c61

Date: 2026-12-14. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The range starts at the cleared head m3 50216ddf (review 108), so there is no gap.

- 50216ddf..5a33f2a7 is the merge of fw/v2-m4 c14d58d3, cleared in review 110. fw-m3
  fast-forwarded to it.
- `git log 7b918c61 ^5a33f2a7 ^50216ddf ^c14d58d3` lists only 7b918c61, by on8st, whose single
  parent is 5a33f2a7.
- On origin, fw/v2-m3 = 7b918c61.

### m3 7b918c61 (3 files, +60 -4)

- The Set IP store write now starts its 60 s at the end of the write. The end is read from the µs
  clock and rounded up to the ms by netcfg::write_end_ms, which is div_ceil(1000).
- Before, SetIpWrites took the ms clock from before the write, truncated, so a deferred write could
  come up to 1 ms short of 60 s. T-B3-36 found two writes 59.999416 s apart (emu ek30 on 5a33f2a7).
- Both board call sites in net.rs pass write_end_ms: the write at the Set IP and the deferred write.
  forbidden.rs pins both.
- A host test covers the truncation and the 60 s gap for ends anywhere within a ms.
- The 60 s is the product's own B3.9 "at most once per 60 s" and decision 0121. It is not a stock
  timing. The addresses in the tests are example values.

## Checks

- Token scan (r67/scan.py): no hits.
- No pin, register, stock sequence, timing or value, EEPROM calibration or crystal value appears.
- Full line g7250-fw-m3 .work/logs/rgate-lit-full7b918c61.log names 7b918c61. It shows 230 "test
  result: ok" lines, 0 FAILED and DONE code 0.

## Verdict

CLEARED, no findings. The cleared head is now fw/v2-m3 7b918c61. No findings are open.
