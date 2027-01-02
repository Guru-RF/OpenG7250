# HIS gate review 619: spec, held branch spec/duc-lead, fe3e5fe9..c4513b46

Range: two commits on the local branch spec/duc-lead, not pushed and held,
on top of the last cleared spec head fe3e5fe9 (review 609). Reviewed
read-only from a local fetch.

- b32281bb (G1, G3): B10.7 "Lead of the DUC I&Q", and its consequences.
- c4513b46 (G2): decision 0157, proposed, applied in the held draft. It
  waits on ON8ST, like 0155 and 0156.

Verdict: **CLEARED as a held draft, no findings.** 0157 stays proposed
until ON8ST decides.

## What changed

1. **B10.7 "Lead of the DUC I&Q" is new.**
   - The lead is the samples in the DUC FIFO that were read out of port
     1029 and not yet fed to the DUC. Samples in the socket or in transit
     do not count.
   - A host that needs N ms of lead keeps its I&Q N + 2.5 ms ahead, plus
     its own transit. The 2.5 ms is the two packets of Table B2-2.
   - The FIFO's capacity bounds the lead, not the socket.
   - Host note: arm, then stream from at least N + 2.5 ms before PTT.
     Keyed, a host catches up only within 0141: about 0.25 ms a packet at
     1 ms apart, so 5 ms takes about 20 packets.
2. **The "5 ms ahead" figures become a 5 ms lead, or 7.5 ms ahead:** B10.7
   item 1, B4.8 0xCF `ddc0_keyed_max`, D35 and T-B6-09.
3. **Test set-ups are stated:** T-B10-55's second half, T-B10-58 and
   T-A3-81 now say "armed first, stream started N before the key".
4. **0157 sets a keyed floor:** the DUC FIFO holds at least 4800 samples
   while keyed. Options (b) 2160 and (c) none are set out. The floor
   appears in B10.7 "DUC FIFO while unkeyed" and in Annex P Table P-1
   and P-4 (P-TIM-2: "at least 4800", where it read "above 0").
5. The CHANGELOG and the generated traceability row are updated.

## Checks made here

- Range: ancestor ok, 0 merges, author and committer on8st. The leak
  scan of the diff and the messages is clean, with 0 stock words.
- **Hardware facts.** The change introduces none:
  - The two-packet socket (Table B2-2) is our firmware's choice, from
    0053 and 08fa2302's socket table (port 1029 RX 4 KiB, which fw-m4
    gave on 2 Jan). It is not a chip fact. 4 KiB holds two 192 ksps
    packets of 240 samples.
  - The DUC FIFO is the firmware's own buffer (Table B9 byte 30 bit [2]:
    "from the firmware's own buffers"). So a floor of 4800 samples keyed
    is a design bound on RAM the build already holds unkeyed, not a claim
    about the board.
  - P-TIM-2's exact capacity and underrun time stay pending HIS-18, as
    before. The 17 MHz SPI figure (MEDIUM) is unchanged and pre-existing.
- **No stock behaviour** is used as a basis. The figures come from 0141,
  0145 (c), 0148, 0022 §63 and 0124.
- **Arithmetic:** a packet is 1.25 ms at 192 ksps, so at 1 ms spacing the
  lead gains 0.25 ms a packet, and 5 ms takes 20 packets, about 20 ms.
  5 ms of lead plus 2.5 ms in the socket is 7.5 ms. Option (b)'s 2160 is
  10 ms plus one 240-sample packet, 11.25 ms. All three are right.
- **Safety:** nothing changes on the TX path. The lead governs only when
  DDC0 may take a slot ahead of port 1029, and that rule still protects
  the DUC against underflow. T-B10-58 keeps the lead under 5 ms ("stream
  started less than 5 ms before the key"), so it still tests the pause.
- **Consistency with dl2a:** the host note's "only what the reads of port
  1029 kept up with (item 2)" matches emu's feed table. Unkeyed beside
  DDC0 at 48 ksps, the image read about 66 % of the packets.

## Notes (no finding)

N1. Item 2 (unkeyed, DDC0 first) puts no floor on port 1029's reads
while DDC0 streams. So "arm, then stream N + 2.5 ms before PTT" does not
by itself give N of lead at the key when DDC0 runs unkeyed beside the
stream. In dl2a the depth at the key's approach was 3120 samples, well
above 5 ms, so the rows are not affected today. Either state that the
set-up gives the lead only as far as item 2's reads keep up, and that a
host wanting certainty streams longer, or give item 2 a read floor. The
first is a wording change; the second is a decision.

N2. The generated traceability row for 0157 says "proposed, not
applied", while the held draft applies it in two sections. This is
trace.py's label for a proposed decision. Leave the file as generated,
but have the CHANGELOG's "applied in the held draft" stand as the
statement.

Cleared spec head: fe3e5fe9 stays the pushed head. The held branch
c4513b46 is cleared as a draft and waits on ON8ST's word on 0157 before
it goes further.
