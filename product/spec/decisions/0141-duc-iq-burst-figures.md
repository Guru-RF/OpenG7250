# 0141 — DUC I&Q bursts the radio must take without loss

- Status: accepted (ON8ST, 2026-12-15, (a), relayed by the openg7250 session); drafted
  2026-12-15. From fw-m3's T-A3-72 finding on port
  1029, relayed by the openg7250 session for ON8ST; draft by this session the same day.
- Date: 2026-12-15
- Builds on: 0053 (Table B2-2: port 1029 receives 4 KB, two DUC0 packets of 1452 bytes with the
  chip's header; the 16 KB receive pool fully given out), 0054 (the same question for port 1027,
  answered with figures and a host SHOULD), B10.7 (DUC0 at 192 ksps, 240 samples per 1444-byte
  packet, one per 1.25 ms), B2.7 and B11.6 (`gap_1029`), B10.5 (underflow, status byte 30
  bit [2]), 0015 (a host that does not know board type 200 cannot transmit), [CH394] (UDP: no
  flow control, a datagram that does not fit is dropped), P-NET-1 (SPI about 17 MHz, about 0.7 ms
  to read one 1444-byte datagram).
- Question for ON8ST: may port 1029 get burst figures as port 1027 has (0054), with a host SHOULD
  on pacing, instead of more buffer (yes = (a))?

Applied (2026-12-15, at acceptance): B10.7 "DUC I&Q bursts" (items 1 to 3, a firmware note, a
host note); Table B2-2's 1029 row (reads at least every 2 ms, pointer); Annex X1 D34; T-B10-54.

## Context

At wire speed a DUC packet arrives in about 0.12 ms; reading it over the SPI takes about 0.7 ms
(P-NET-1). Port 1029 holds two packets. Three or more packets back to back overflow it whatever
the firmware does, and the chip drops the excess without a count of its own; the loss shows in
`gap_1029` and as an underflow. The spec gives no figure for what the radio must take on 1029,
so T-A3-72 and any keyed run with a bursting host have no pass criterion.

What hosts do (public sources, read 2026-12-15):
- **Thetis** (TAPR master 619b13f3, ChannelMaster `obbuffs.c` `OutBound` and `ob_main`,
  `network.c` `sendOutbound`): one packet per 240 samples, sent by a thread without a timer, so
  the packets of one call go out back to back; the TX block at 192 ksps is 256 samples
  (`cmsetup.c` `getbuffsize`), so one packet per call and two on about every fifteenth. In effect
  paced, at most two back to back (not traced: whether the TX DSP batches its calls).
- **piHPSDR** (dl1ycf master 7060cabd, `new_protocol.c` `new_protocol_txiq_thread`,
  `transmitter.c`): a send thread with a minimum spacing of 550 µs; the TX block at 192 ksps is
  2048 samples, about 8.5 packets every 10.67 ms. So bursts of 8 to 9 packets 0.55 ms apart, then
  about 6 ms of silence. At 0.7 ms per read the radio falls behind by about 3 packets within a
  burst and loses about one, at any read rate, with a two-packet buffer.
- **SparkSDR:** closed source; no public statement found.

A host must know board type 200 to transmit at all (the arm, 0015), so every host that sends DUC
I&Q to a G7250 is already changed for it.

## Decision ((a), accepted)

1. On port 1029 the radio MUST process without loss (a) two packets back to back at wire speed
   when no third arrives within 2.5 ms of the first, and (b) any sequence with at least 1 ms
   between packets. The firmware reads the socket at least every 2 ms keyed and unkeyed (Table
   B2-2 now says 2 ms, not 2.5 ms) and holds the packets in its own FIFO (B10.7).
2. The figures hold at the SPI clock known to work and do not depend on P-NET-1; a faster clock
   adds margin only.
3. A host SHOULD send DUC I&Q packets at least 1 ms apart, at most two back to back; a host that
   forms its TX signal in blocks SHOULD pace the packets of a block (a send thread with a minimum
   spacing of 1 ms keeps the mean rate of 1.25 ms per packet with margin). Packets beyond these
   figures may be lost at the CH394 without a count of their own; the loss shows in `gap_1029`
   and as an underflow (status byte 30 bit [2]).
4. Spec text: B10.7 gains a "DUC I&Q bursts" paragraph (items 1 to 3, as "High Priority bursts"
   in B2.3); Table B2-2's 1029 row points to it; Annex X1 gains the host note; T-A3-72 or a new
   T-B10 row: a pair at wire speed, and 40 packets at 1 ms, keyed, with no gap and no underflow.

## Alternatives considered

- (b) **More buffer on 1029** (8 KB, five packets): the 16 KB receive pool is fully given out
  (0053), and sizes are powers of two. The 4 KB could come only from port 1027 (down to 2 KB, one
  High Priority packet, reversing 0054 item 1) or from ports whose single-packet hold is already
  the minimum (1025, 7250 at 2 KB for one 1444-byte packet). It would absorb piHPSDR's bursts of
  9 at 0.55 ms (backlog about 3), but at the cost of lost High Priority stops or runs.
- (c) **Firmware only** (read 1029 more often): cannot help; at 0.7 ms per read the radio cannot
  keep up with packets 0.12 ms or 0.55 ms apart, so a two-packet buffer overflows within a
  burst of three at wire speed or about nine at 0.55 ms.
- (d) **Leave it:** no pass criterion; piHPSDR's TX would lose about one packet per 10.67 ms
  block, heard as clicks, with no spec text saying whose fault it is.

## Recommendation

(a). It mirrors 0054 for port 1027, needs no buffer the chip does not have, and costs a host
that is already changed for the G7250 one pacing rule. Thetis appears to meet it as is;
piHPSDR's send thread would need its 550 µs spacing raised to 1 ms (one constant), or a faster
SPI clock (P-NET-1 at 50 MHz reads a packet in about 0.24 ms) would give the margin later.

## Cost

- Spec text: B10.7 one paragraph, Table B2-2 one pointer, Annex X1 one note, one T-row.
- Firmware: none beyond the reads it already does (at least every 2 ms, a 20-packet FIFO).
- Hosts: the pacing of item 3 (piHPSDR: the spacing constant). tb: one row. ctl: none.

## Consequences

- Applied as above. A bursting host's losses beyond the figures are not a firmware fault; T-A3-72
  and T-B10-54 are judged with a host that keeps item 3.

## Sources

- Spec Table B2-2, B2.3 "High Priority bursts", B10.5, B10.7, B2.7, B11.6, record `duc_format`;
  decisions 0015, 0053, 0054; P-NET-1; [CH394] section 12.2.4; Thetis (github.com TAPR
  OpenHPSDR-Thetis, master 619b13f3, ChannelMaster obbuffs.c, network.c, netInterface.c,
  cmsetup.c); piHPSDR (github.com dl1ycf pihpsdr, master 7060cabd, src new_protocol.c,
  src transmitter.c); fw-m3's T-A3-72 finding relayed by the openg7250 session (2026-12-15).
