# HIS gate review 404: spec/draft 3ef8d84a..d804ae62

Verdict: **CLEARED**, no findings. One note (N1) on the keying stop's wording for after it lifts.
Cleared spec/draft head: d804ae62.

## Range
- 3ef8d84a is an ancestor of origin/spec/draft d804ae62. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+16 -8): analysis/r1.0-pr-checklist.md and analysis/release-notes-r1.0-draft.md.
- Saved in .work/clean-room/r404/.
- openg7250 reports ff, lint 0 of 609 and scan clean.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none. The removed lines are status prose, replaced.

## Content
- **emu's cd323efe reruns,** reported as not counted:
  - T-A3-76: 1001 of 1001 keys in their window, and the store-exact unkey order 1001 of 1001 with no chain A change before RF gone. That is the first evidence that 306f8e5d works in a run. The band coverage, 894 of 1000, is under study by tb.
  - T-B11-18: one extra rx_late in each of 3 short runs, traced to a 1444-byte datagram copy holding DRDY off about 42 µs. fw-m4 is on it, as with 19d23008's chunking.
  - T-B10-55: still fails at 192 ksps, with DDC0 losing 21.0 % against 18 %.
  - At 48 ksps, the keyed part lost 0 to 3 port-1029 datagrams. That is reported as a loss, not excused.
  - The keyed management parts are each under 1 ms. That is 253cc532's measurement, answering 374 N1: no part reaches 1.4 ms.
  - The rest of the 48 ksps losses fall unkeyed under DDC0's catch-up (B10.7 item 2), which is lawful.
  - "No result of these is claimed as counted": right.
- **spec's answer to fw-m4, with no text change:** B10.7 item 1's keyed interval ends at the unkey, since B10.5 treats a radio as unkeyed from RF off; item 2 applies through the wait for RF gone; and the DUC is not fed then.
  - That is consistent. During the RF-gone wait no DUC sample goes out, so DDC0 having the bus first loses only the host's unkeyed DUC data. It touches nothing of the unkey's order or timing.
- **The keying stop** now waits only on emu's write-logged rerun of the seven session-end rows and T-A3-81 on the cd323efe set (i4), with tb's h5 (399 to 401) named as in. That matches what I asked in (g), h7 and i4.
- **Clean-room.** Status text in bench terms. No stock behaviour.

## Note
- **N1. Say which images may key once the stop lifts.**
  - The bullet reads "No radio keying with any image until …", and says why: "every image before 306f8e5d can release chain A's T/R bit under RF".
  - When i4 lifts the stop, the text should say plainly that only images from 306f8e5d on may key. In practice that means images from the cd323efe set on, which also carry 90edbd24's stop order and 07d02618's tick, each image still gate-cleared for keying. The counted image 660a2a4e and every earlier image may never key a radio.
  - As written, a reader could take the stop's end to free every image.
