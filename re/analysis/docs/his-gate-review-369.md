# HIS gate review 369: fw/v2-m4 371fe598..40b6f87d

Verdict: **CLEARED**, no findings. Spec's open checklist item (d067c539, section 5) has its audit, as my review 368 asked.
Cleared fw/v2-m4 head: 40b6f87d.

## Range
- 371fe598 (cleared in 366) is an ancestor of origin/fw/v2-m4 40b6f87d. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed: product/firmware/docs/tx-lock-audit.md (+23), docs only.
- Saved in .work/clean-room/r369/.
- **Full line** (rgate-test-40b6f87d.log):
  - 325 "test result: ok", none with failures;
  - FULL-LINE-OK 2;
  - eleven ==RUN== and eleven CLIPPY-OK;
  - no FAILED;
  - ==COMMIT== 40b6f87d;
  - "rgate: ended DONE code 0".
- Flash is unchanged: A 224684, B 224716.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
Section 13 re-checks, on 371fe598, every path changed after dbaae19c. For each it asks whether the path can raise the drive or key while TX is locked, and names the guard, the place and the tests. I checked each row against what I reviewed.

| Path | Audit's answer | My check |
|---|---|---|
| 9028cc17, the keyed interval from the first step | No: it widens only what counts as keyed beside a DUC stream, for DDC0's pause and 1029's reads | It reads the key path's state and starts no key. The key comes only through try_key. Matches. |
| cd9a22ac, PA10 last | No: only the order at the unkey, every pin to its safe level | Matches 358 (A3.9a's order, RF already off). |
| 3c7efd6e, the key-fail mark | No: a status byte, nothing keyed | Matches 358. Section 13 also notes that section 12's row ("to the next tick") is now "to the next fault check". |
| f3857a77, the keyed timeout's stamp and held check | No: a later unkey by at most 3 ms, within KT + 10 ms, and another sender cannot hold it past 3 ms | Matches 358 and spec c2232be0 and 89400955. 358 N2 (the 5 ms tick-gap assumption) stays with the reruns and the radio-day row (360). |
| 1d566f99, (b1) | No: the status period only; A3.4 acts in the radio | Matches 358 and D37. |
| 4822f093, the step bound | No: more checks, so the safety tick gets more chances to run | Matches 358. |
| 660a2a4e, T-B10-51 first_press | No: latched only after try_key has keyed, the keyer's input | Matches 333. |
| The 0152 (a) cost cuts | No: the same results at lower cost, the limits' inputs the same | Matches 294 to 329. |

- **Paths with no audit role** are listed: 13189f40, 582f92ae, a977e4b8, 41170c07 and ef9bbf45, along with the flash savings that only move code out of line (366).
- **Clean-room.** Our own firmware's audit. The pin names are cleared HIS names. No stock behaviour, no new hardware fact.
