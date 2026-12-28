# HIS gate review 503: spec/draft aec19fea..70abc7dd (T-B10-32: where the underflow starts)

Verdict: **CLEARED**, no findings.
Cleared spec/draft head: 70abc7dd.

## Range
- aec19fea is an ancestor of origin/spec/draft 70abc7dd. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+8 -1): spec/network-interface.md (B10.5 "Start") and spec/CHANGELOG.md.
- Saved in .work/clean-room/r503/.
- openg7250 reports ff, lint 0 of 609, trace 0 and scan clean.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.

## Content
B10.5 "Start" now says the underflow starts at the key of A3.1a: "the moment every key condition holds and the key sequence of A3.9a item 4 starts, B10.5a's key-on; with an RF-path change, the end of the one settle; not the RF enable at the sequence's end, which B10.5b calls 'the PTT key'".

- **Consistent with the rest of B10.5.** P-TIM-2's floor, "the underrun time MUST be at least the key latency plus one DUC packet period" (line 3878), only makes sense with the underflow counted from the key: it keeps a host's first packet, arriving after the key latency, from being cut. Counted from RF enable, the floor would serve no purpose. So the text points this way already, and the change states it.
- **Consistent with 9308a1ad:** with an RF-path change, the key-on is the end of the one settle.
- **Safety:** either way, no I&Q means zero samples. The bound only decides when the unkey must come.
- So the image's `DucFifo::key` at RF enable is a firmware finding against B10.5, as spec says. The floor is met on this build: 75 ms against 50.9 ms.

## For the placement (fw-m4, 28 Dec)
- RF off came at about +95.9 ms. 125.9 ms was the end of the unkey sequence, the T/R return after `t_rf_off`, not the unkey.
- With the key at the end of the one settle (about +20.4 ms), RF off is about 75.5 ms after the key, inside B10.5's underrun time to underrun time + 10 ms (75 to 85 ms).
- So the image may meet B10.5 as now worded, and T-B10-32 must measure to RF off (A3.9a item 1c), from the key as defined here, not to the end of the unkey sequence.

## Clean-room
Spec text. No stock behaviour.
