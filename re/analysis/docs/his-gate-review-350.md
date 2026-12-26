# HIS gate review 350: spec/draft c2232be0..2be6ed0e

Verdict: **CLEARED**, no findings. 349 N1 is closed. One note (N1).
Cleared spec/draft head: 2be6ed0e.

## Range
- c2232be0 is an ancestor of origin/spec/draft 2be6ed0e. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+8 -3): spec/network-interface.md (B10.5) and spec/CHANGELOG.md.
- Saved in .work/clean-room/r350/.
- openg7250 reports ff ok, lint 0 of 609, trace 0, regmap clean and scan clean.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
- **349 N1. Closed.**
  - B10.5 now reads "never before *that packet's* arrival".
  - It adds the duty: before acting on the keyed timeout, the firmware checks port 1027's socket. The received size is enough (B2.3 item 1), because a newer packet held there unread has arrived, and an unkey against it would be early.
  - This keeps the lower bound true for the owner's last packet, not only for the last packet read.
- **The upper bound.** The sentence before still requires the unkey by `KEYED_TIMEOUT` + 10 ms after the arrival. A3.10 still forbids load delaying an unkey. The check is a size read and adds no meaningful time.
- **The CHANGELOG line** is extended to match. Editorial stays right: the new sentence states what the lower bound already required.
- **Safety.** No bound widens. The stall backstop (`KEYED_TIMEOUT` + 20 ms, A3.6) is untouched.
- **Clean-room.** Our own spec terms. No stock behaviour, no hardware fact.

## Note
- **N1. A held packet defers the unkey only until it is read.** The size check cannot tell whose packet is held. Both bounds count from the *owner's* last packet, so a non-owner packet in the socket does not count.
  - The firmware can therefore treat a non-empty socket only as a reason to read it first. If the packet read is not the owner's, the unkey goes ahead, still within `KEYED_TIMEOUT` + 10 ms.
  - Read the other way, a stream of foreign packets on port 1027 could keep postponing the unkey. The +10 ms upper bound already forbids that, so this is not a finding.
  - One clause would close the reading: "a held packet counts once read and found to be the owner's; the unkey still comes by `KEYED_TIMEOUT` + 10 ms".
  - fw-m4's T-A3-81 fix can do exactly this.
