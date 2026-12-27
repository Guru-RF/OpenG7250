# HIS gate review 464: fw/v2-m4 08e38ede..63ed54e0 (the TX-lock audit, section 14)

Verdict: **CLEARED**, no findings, one note (N1).
Cleared fw/v2-m4 head: 63ed54e0. The audit's section 14 closes spec's reopened audit item.

## Range
- 08e38ede (cleared in 462) is an ancestor of origin/fw/v2-m4 63ed54e0. One commit, docs only, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- The only file changed is docs/tx-lock-audit.md (+31).
- Saved in .work/clean-room/r464/.

## Full line
Its own log shows 325 ok with none failing, 12 CLIPPY-OK, FULL-LINE-OK, no FAILED, `==COMMIT== 63ed54e0`, and DONE code 0. Flash is 225036 and 225068, unchanged.

## Scans
- Diff token scan: no hits. Message scan: "latch", our own term.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
Section 14 asks, for each path added since 371fe598: can it raise the drive or key while TX is locked (no `KeyPermit`)? Each row gives a guard, a place and tests, checked at 08e38ede, against the gate's reviews:
- **07d02618:** the tick due at RF gone. It runs the same tick sooner and makes no permit.
- **13777f6f:** the settle inside the key sequence. The key still goes only through `try_key`, and only where `key_settles` holds (the emulator keying build).
- **306f8e5d:** no relay frame while the unkey waits. It holds a frame back, writes nothing and keys nothing.
- **90edbd24 and 988fc4f1:** the safe state's T/R head. Only the order changes; every pin goes to its safe level within check-safe-margin's 20 µs.
- **5886a726:** RF gone from RF off done. The wait is the same or longer.
- **0cec9687:** the keyed timeout's due time. It brings an unkey sooner.
- **3174ca94 with 9c7c45fe:** 0153 (a). A key may come up to 1 ms later, still through `try_key`, and the budget refuses more sets.
- **08e38ede:** the latch skipped while the settle is item 3's wait. It latches less, never more.

The tail names the commits on no audited path (40b6f87d, 09dc1edd, 19d23008, 253cc532 with its revert 96ac206e, c306d78f) and the tests-only ones. Every answer is "No", and each matches what 410, 426, 441, 447 and 462 found.

## Note
- **N1. The 13777f6f row says what that commit does to the TX lock** (nothing), **but not that it also latched an iambic press as the first element at once when the relays had to move.**
  - That was the T-B10-51 (2) keying fault (453), fixed in 08e38ede. The 08e38ede row refers back to "13777f6f, above".
  - It is not a TX-lock path, since the key had its permit. So the row's "No" stands.
  - But the audit is read as the list of what changed on the key paths. Add one sentence to the 13777f6f row: "It also latched an iambic CWX press as the first element at the edge when the relays had to move, so a release inside the settle still gave an element (T-B10-51 (2), gate 453); fixed in 08e38ede (below)."
  - Next docs commit. Not blocking.

## Clean-room
Our own firmware's audit. No stock behaviour.
