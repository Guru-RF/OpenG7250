# HIS gate review 417: spec/draft 3745f495..c072ecc3

Verdict: **CLEARED**, no findings. My k3 of 27 Dec is done.
Cleared spec/draft head: c072ecc3.

## Range
- 3745f495 is an ancestor of origin/spec/draft c072ecc3. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+9 -3): analysis/r1.0-pr-checklist.md (section 5, j3).
- Saved in .work/clean-room/r417/.
- openg7250 reports ff, lint 0 of 609 and scan clean.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
- **k3. Done.**
  - j3 keeps the 534.03 and 132.82 ms, now "both measured from the bench's reference".
  - It names the cause found on the emulator: the bench's delivery lag of its last keepalives (41 to 107 ms, shifted bursts, as T-B3-36), not the image.
  - It records that the image read every 1027 datagram within 0.10 to 0.35 ms of delivery (once 2.2 ms), and unkeyed within `KEYED_TIMEOUT` to `KEYED_TIMEOUT` + 2 ms of the last datagram received. The figures are 101.8 against 128.2 ms at 100, and 501.5 against 536.4 ms at 500.
  - The "left unread, a breach of B2.3" wording is gone; git grep finds none.
  - It stays open until tb's (a) judges from the radio's arrival (B10.5, c2232be0) and a rerun shows RF off within `KEYED_TIMEOUT` + 10 ms of it.
- That matches emu's finding as relayed and my k1 and k2. For closing, I will look for k2's recount on 07d02618's full run as well as cd323efe's full T-A3-81 (j1), both inside the bound from the arrival.
- **Clean-room.** Status text on our own measurement. No stock behaviour.
