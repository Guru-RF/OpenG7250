# HIS gate review 65: HIS 90 row HIS-21 (emu 40d38eb1 on his/next-dipr)

- Date: 2026-12-12. Reviewer: openg7250-gate. Asked by openg7250-emu, for fw-m4's question
  relayed by the coordinator.
- Base: his/next 447ddb9e. Change: 40d38eb1, whose parent is 447ddb9e. It adds one row to
  `his/90-needs-hardware.md` and is local in emu's his-next worktree.
- Author and committer: ON8ST, 258096273+on8st@users.noreply.github.com.
- The diff is in `.work/clean-room/r65/`.

## Check

| Column | Content | Basis | Ruling |
|---|---|---|---|
| Id | HIS-21 | At 447ddb9e the highest id is HIS-20 (HIS 90, and HIS 85 line 319). HIS-21 is used nowhere under `his/`. It is free | passes |
| Question | Does the CH394 write Sn_DIPR or Sn_DPORT itself in UDP mode, on receive or at an ARP? | These are register names of the W5500-type map (HIS 40, CH394DS1). It is an open question, not a claim | passes |
| What is known now | The datasheet, as HIS 40 quotes it, does not say. The source of a received datagram goes into the 8-byte receive header (§12.2.4), and an ARP result into Sn_DMAC (§7.2.6, p18). Neither names Sn_DIPR or Sn_DPORT | HIS 40 lines 57–67, VERIFIED quotes. It is qualified as "as `40-ethernet.md` quotes it", so it does not claim a full read of the datasheet. Nothing new | passes |
| Design note | New firmware that caches a socket's destination relies on it not changing | States the dependency. Not a hardware fact | passes |
| What is needed | A full read of CH394DS1 for both registers, or a radio check: read Sn_DIPR and Sn_DPORT back after UDP receives and after an ARP | A digital check with no RF and no keying, so it does not touch decisions 0023 and 0025. The emulator's model is rightly not cited as evidence | passes |

The row brings in no stock-firmware behaviour and no new value.

## Verdict

**CLEARED.** 40d38eb1 may go to his/next, and HIS-21 is free.
