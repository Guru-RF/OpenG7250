# CH394 model (Main Ethernet controller)

`models/csharp/G7250Ch394.cs` with `platforms/g7250_main_spi6_ch394.repl`
(stock runs, no network) or a per-boot repl with the bridge port (product
runs, `docs/PRODUCT-RUNNER.md`). Replaces the earlier register-file model in
`G7250Slaves.cs`.

Sources: his/40-ethernet.md (SPI6; CS# PG15, RST# PB5, INT# PC13 active low;
register-compatible with the W5500 per the CH394 datasheet), the public
W5500 datasheet (register map, socket commands, buffer handling) and, since
gate review 11 (2026-11-28), **CH394DS1 V1.2** ("CH394 手册 1", 2025-06-19,
the CH394Q over SPI). No firmware-specific behaviour. CH394DS1 names the
registers differently at the same addresses: VERSIONR is CHIPV (0x0039), Sn_SR
is Sn_STA, Sn_MR is Sn_MODE, Sn_CR is Sn_CTRL, IR is GINT, CONFLICT is
IP_CONFLI. The model and this page keep the W5500 names, with the CH394 ones
where it helps.

## What it models

- icmp.unreach (B11.10, 2026-12-06): UIPR (0x0028..0x002B), UPORTR (0x002C..0x002D) and IR bit 6 (UNREACH) set now,
  as the W5500 register map has them; **not yet checked** against CH394DS1 V1.2 §7.1.7 (GINT UNREACH, UNIP, UNPORT).

- SPI frames `[addr hi][addr lo][control = BSB<<3 | RWB<<2 | OM]` plus data
  with auto-increment, framed by CS#; RST# low resets the chip; MR.RST software
  reset.
- Common registers: GAR, SUBR, SHAR (the chip's own MAC, set at
  construction: 02:00:00:00:72:50), SIPR, IR/IMR, SIR/SIMR, RTR, RCR, PHYCFGR
  (link up, 100 Mbit/s full duplex; `SetLinkSpeed` 0/10/100 changes it; no
  traffic while the link is down), VERSIONR (CHIPV: 0x04, the W5500 value;
  **emulator assumption**, not stated in CH394DS1 V1.2, which gives the reset
  value as 0xXX, §7.1.16 and table 6-1).
- 8 sockets: Sn_MR, Sn_CR (OPEN, CLOSE, SEND, SEND_MAC, RECV), Sn_IR (write 1
  to clear), Sn_SR, Sn_PORT, Sn_DIPR, Sn_DPORT, buffer sizes, Sn_TX_FSR,
  Sn_TX_RD/WR, Sn_RX_RSR, Sn_RX_RD/WR, Sn_IMR; TX and RX buffers with
  wrap-around.
- UDP: SEND sends TX_RD..TX_WR as one datagram to Sn_DIPR:Sn_DPORT; a
  received datagram is written with the 8-byte header (source IP, source port,
  length) and sets Sn_IR.RECV; Sn_MR.BCASTB blocks broadcasts; a full buffer
  drops the datagram.
- The destination address (2026-11-26): the bridge's frames carry the datagram's
  destination IP (frame type 8). The chip takes a unicast only when that address
  is its SIPR, as in UDP mode on the hardware; any other unicast is dropped before
  the sockets, counted, and logged in net.log as `dropped` with reason
  `not our address` (socket: the UDP socket open on that port, else -1).
  Broadcasts (flags bit 0) are not checked against SIPR. Frames of types 2 and 7
  (no destination) and `net.inject` datagrams are still delivered by port alone.
  Before that date the model delivered every datagram by port alone, so a datagram
  for the radio's former address reached the image as if for the current one.
- MACRAW on socket 0 (2026-11-26, format v1.6 eth.log). OPEN with Sn_MR protocol
  0x04 on socket 0 gives Sn_SR 0x42 (SOCK_MACRAW). SEND passes TX_RD..TX_WR as one
  Ethernet frame to eth.log (`from_radio`) and to the bridge (frame type 10); the
  bridge writes it to the capture and to arp.peer, never onto the host network. A
  frame from the bridge (type 11) keeps its place among the datagrams (the same
  arrival pacing), goes into socket 0's RX buffer behind a 2-byte length, sets
  RECV, and is logged `to_radio`; a frame not taken is logged `dropped` with its
  reason (link down, no socket, BCASTB, MMB, MFEN, MIP6B, no buffer, buffer full).
  UDP sockets keep their datagrams; frames reach only MACRAW.
  - **VERIFIED** against CH394DS1 V1.2 (gate review 11):
    1. MACRAW exists on socket 0 only (table 7-8 §7.2.1 p. 15, table 7-11 p. 17,
       table 8-5 p. 24, §12.2.7 p. 41);
    2. Sn_SR (Sn_STA) reads 0x42 when it is open (table 7-9 p. 16, table 7-11
       p. 17);
    3. a received frame is stored behind a 2-byte length field (§12.2.7 p. 41);
    4. the Sn_MR (Sn_MODE) bits in MACRAW (table 7-8 §7.2.1 p. 15): bit 7 MFEN
       passes only the chip's own MAC and broadcast (no multicast); bit 6 BCASTB
       drops broadcast; bit 5 MMB drops multicast, with no MFEN condition; bit 4
       MIP6B drops IPv6 (ethertype 0x86DD). The model checks BCASTB, MMB, MFEN,
       MIP6B in that order, and the first that matches names the drop (with MFEN
       and MMB both set, a multicast is "multicast blocked (MMB)"). Until
       2026-11-29 the model followed the W5500 (MFEN passed multicast unless MMB,
       MMB only with MFEN; gate review 11 F1 and F2).
  - **Emulator assumptions**, not stated in CH394DS1 V1.2:
    1. the TX buffer holds the frame from the destination MAC on, without FCS,
       and the chip adds no padding (§12.2.7 says only that MACRAW passes data
       transparently);
    2. the RX length field is big-endian (§7.1 gives big-endian for the
       registers only) and counts the frame alone (`G7250_MACRAW_LEN_HEADER=1`
       counts the 2 header bytes too, as the W5500 datasheet does);
    3. with none of the four filter bits set, the socket takes every frame.
- IP conflict (2026-11-27, format v1.6 ip.conflict). IR bit 7 (CONFLICT) is set by
  the bench's `ip.conflict raise`. While `ip.conflict auto` is on, the bridge sends
  the arp.peer frames as type 12, and one of them sets CONFLICT on arrival when it is
  ARP, its sender IP is the chip's own non-zero SIPR, and the link is up. Writing 1
  to the bit clears it: **VERIFIED** (GINT bit 7 IP_CONFLI, RW1Z, §7.1.7 table 7-2
  p. 11; its enable is GINTE bit 7, §7.1.8 p. 12). The trigger is an **emulator
  assumption**: CH394DS1 V1.2 says the chip raises it when another device on the
  subnet uses its IP address, not which frames, in which socket modes, or whether
  it needs the link. The IPv6 bit (GINT bit 2, IP_CONFLI_V6, table 8-3 p. 23) is
  not modelled (the model is IPv4 only).
- INT# from (SIR & SIMR) and (IR & IMR).
- The network is the runner's bridge (local TCP link). The address the image
  programs (SIPR, SUBR) is reported on it, so the runner learns the radio's
  address from the image itself: at the write of SIPR's last byte, 0.0.0.0
  included (2026-12-14: the image giving its address up), and at a SUBR write
  while SIPR is not 0.0.0.0.

- Socket buffers: Sn_RXBUF_SIZE (0x1E) and Sn_TXBUF_SIZE (0x1F) per socket in
  whole KiB, 0 to 16 (**VERIFIED**: 1 KiB blocks, 0 to 16 KiB per socket, 16 KiB
  per direction, CH394DS1 V1.2 §6.2 p. 9 and §7.2.12-13 p. 19; the 32 KiB of the
  feature list is the total of both directions), not only powers of two. Size 0
  means no buffer: received
  datagrams for that socket are dropped, TX_FS reads 0, SEND sends nothing. A
  buffer byte is addressed by (16-bit pointer or SPI address) mod size, the same
  in the SPI access and in the model's own copies. **Emulator assumption:** how
  the CH394 maps a 16-bit pointer onto a buffer whose size is not a power of two
  is not stated in CH394DS1 V1.2. The sum per direction is not checked against
  16 KiB.

## Link speed changes (2026-12-01)

`link.set` between 10 and 100 Mbit/s takes the link down at once and brings it up at the new speed
`RenegotiationUs` of emulated time later: a stand-in of 1.5 s from IEEE 802.3 clause 28 auto-negotiation
(break_link_timer 1200 to 1500 ms), a public standard, not measured on this unit; the CH394 material gives no figure.
The runner's `G7250_LINK_RENEG_US` sets it, 0 gives the one-step change. Down, and up from down, change at once.
Before, the speed changed in one step with the link up (T-B5-12 on fw/v2 2626c4f). Self-test T-EMU-48.

## Not modelled

- **The chip's own ARP in UDP mode** (gate review 11 F3). CH394DS1 V1.2: SEND
  (20H) in UDP mode first gets the peer's MAC by ARP (table 7-9 p. 16, where
  SEND_MAC 21H is "the same as SEND, but without ARP", sending to Sn_DMAC);
  Sn_DMAC holds the MAC the ARP found (§7.2.6 p. 18); an ARP timeout sets Sn_INT
  bit 3 TIMEOUT (§7.2.3 p. 17); RTIME is the TCP and ARP retransmission time
  (§7.1.11 p. 13; the retry count register RCN, §7.1.12, RCNT in table 6-1,
  does not name ARP); MODE bit 1 FARP forces an ARP request before every UDP send (§7.1.1
  pp. 10-11). The model does none of this: SEND delivers at once, with no ARP
  request on the link, Sn_DMAC is not filled, TIMEOUT is never set, SEND_MAC is
  sent as SEND, and FARP has no effect. The model logs it once per boot ("CH394:
  not modelled: ARP in UDP mode", and FARP and SEND_MAC once each), and every
  product run's result.json names it in its run-level `notes`. Until
  2026-11-29 this page said "the chip does no ARP of its own in UDP mode"; that
  was wrong. Modelling it is an open item, taken up only if the firmware or the
  bench needs the chip's ARP timing.
- TCP and MACRAW on sockets 1 to 7 ("not modelled: CH394/Sn_MR protocol ..."),
  ICMP behaviour, timeouts and retransmission, fragmentation, wake-on-LAN, PPPoE,
  IPv6, timing.

## Tests

`firmware-tests/bench/net_test.c` with the runner self-check
(`docs/PRODUCT-RUNNER.md`): link status, UDP socket open, echo through the
bridge from three hosts and as a broadcast. Since step 1g the stock Main's own driver
reads the chip through SPI6 and the BDMA: chip version, MAC, and its UDP socket
opens.
