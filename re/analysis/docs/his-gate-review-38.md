# HIS gate review 38 — clean-room check of fw/v2-m1 73a5ed6f..9ce407a0 and fw/v2-m4 b9e87775..6b266ad7

Asked by openg7250 on 2026-12-10. The question: does either range carry any
hardware fact beyond his/next d3da8b9e?

Each range is one commit, with the on8st noreply address as author and
committer. The diffs are in `.work/clean-room/r38/`.

| Commit | What it states | Source | Result |
| --- | --- | --- | --- |
| 9ce407a0 (m1) session, p2 | a C&C packet on a link that is down or below 100 Mbit/s ends the running session before anything acts on it; after a CH394 reset the link counts as down | spec B5.8, B5.1a, B5.4; HIS 40 (1cc7d87e: link down after the software reset until PHY_CFG bit 0) | spec, HIS |
| 6b266ad7 (m4) ddc | a ring overflow absorbed by the key or unkey sequence's own clear is a planned discard (no byte 30 bit 0, no rx_lost, the number still skips); one absorbed by any other clear is a loss; at 192 kS/s, 4 samples per DRDY | spec B11.7 (f4f38b4, f63c927); HIS 80 rate table (MEDIUM) | spec, HIS |

- Neither commit names a pin, register, address or part beyond the cleared
  HIS.
- Neither carries a factory sequence, timing or value.
- The test numbers (74 DRDYs, a ring of 64 DRDYs, 40 samples) are our own
  ring sizes and fixtures.

**fw/v2-m1 73a5ed6f..9ce407a0 and fw/v2-m4 b9e87775..6b266ad7: CLEARED.**
No hardware fact beyond HIS d3da8b9e.
