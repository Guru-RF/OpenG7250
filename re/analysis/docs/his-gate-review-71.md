# HIS gate review 71: fw/v2-m4 6da10fde..223fd17d and the integration head 8fd028c8

- Date: 2026-12-13. Reviewer: openg7250-gate. Asked by openg7250 before the push of fw/v2-m1
  to 8fd028c8.
- Base: his/next 40d38eb1.
- Ranges asked:
  - fw/v2-m4 6da10fde..223fd17d. This starts at the cleared head (review 68), so there is no
    gap.
  - fw/v2-m1-int 8fd028c8: a merge of a6532c86 (cleared in review 70) with 223fd17d.
- The diffs are in `.work/clean-room/r71/`.

## fw/v2-m4 223fd17d

- **ch394 `poll_send`.** A deferred datagram is completed first, so its SEND counts as under
  way. A later send, close or send_done on the socket now waits for it.
  - The comment cites HIS 40 for "no close straight after a SEND". HIS 40, F2-Q6 (lines
    84–88) says new firmware MUST NOT CLOSE or re-open a socket after a SEND until
    INT_SEND_SUC or INT_TIMEOUT. This is a correct use of the HIS.
  - "emu's R1 hang ... at 48 kS/s" is provenance: where the bug was found. It is not stated as
    the board's behaviour.
- **The model test.** The test chip counts SENDs issued while one is under way and holds
  SEND_OK, as for an ARP under way. The offsets (0x02 Sn_INT, 0x0C Sn_DIPR, 0x10 Sn_DPORT; bits
  0x10 and 0x08) are the CH394 map in HIS 40 (table 7-10).

**Nit N1 (no change required).** The model's field comment says "the chip takes one SEND at a
time per socket". HIS 40 does not state this as a chip fact. It gives the documented send
flow, which waits for Sn_CTRL to read 0x00, and the safe rule that the firmware waits for
INT_SEND_SUC or INT_TIMEOUT. The test only counts SENDs that overlap, which suits that rule.
A wording such as "the firmware issues one SEND at a time per socket (HIS 40's safe rule)"
would avoid reading it as a datasheet fact.

## fw/v2-m1-int 8fd028c8

- Its parents are a6532c86 and 223fd17d. `git show --remerge-diff` is empty, so the merge is
  clean and has no resolution.
- The only commit beyond the cleared heads (a6532c86, review 70; 223fd17d, here) is
  8fd028c8 itself.

## Verdict

**CLEARED.** Nit N1 needs no change before clearing. Nothing goes beyond his/next 40d38eb1
or comes from stock firmware. fw/v2-m1 may go to 8fd028c8. After the push, the cleared heads
are fw/v2-m4 223fd17d and fw/v2-m1 8fd028c8.
