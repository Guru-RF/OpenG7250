# HIS 40 — Ethernet / LAN

**Evidence:** pins and SPI settings from g7250-base `main_unit/docs/peripherals.md`
(SPI6 section, VERIFIED in the firmware analysis, **rests on disassembly**);
register layout per the CH394 datasheet (WCH CH394DS1 V1.2). CH394DS1 covers the
CH394Q only (the CH394L is in CH394DS2); the Main's variant is taken to be the
CH394Q (PROBABLE: it is used on SPI6 only), with the package marking as the check
(`90-needs-hardware.md`). CH394DS1 never names the W5500: every "as on the W5500" below is our own comparison of the two
published register maps, not a claim of the CH394's maker. Emulator (re/emu
B2): a W5500-register-compatible model on SPI6 with CS on PG15 is accepted by the
factory image; this shows consistency with a model built from the disassembly,
not hardware evidence.

- The Main's LAN controller is a **CH394** (its register map matches the
  W5500's, by our comparison; CH394DS1 does not say so) on **SPI6**, used by
  nothing else on that bus (HIGH). The LAN connector is on the Main unit (HIGH).

| Signal | Pin | Notes | Tag |
| --- | --- | --- | --- |
| SCK / MISO / MOSI | PG13 / PG12 / PG14 (AF5) | SPI mode 0, 8-bit, MSB first | VERIFIED |
| CS# | PG15 | GPIO, active low | VERIFIED |
| RST# | PB5 | active low | VERIFIED |
| INT# | PC13 | active low, needs a pull-up | VERIFIED |

- **MAC address (F2-Q3):** the CH394 provides the MAC address in its own
  register set after reset; the factory firmware does not store one in the
  EEPROM (HIGH, firmware analysis). The CH394 leaves the factory with an
  IEEE-assigned MAC address burned in (CH394DS1 V1.2, §7.1.4, p11; VERIFIED,
  datasheet), so each unit has its own. Reading it on two units is the radio
  check (`90-needs-hardware.md`).
- **Reset timing (F2-Q1):** CH394DS1 V1.2, §10.4.3, table 10-6, p36
  (VERIFIED, datasheet): RST# low for at least 1 us; after RST# goes high, or
  after a reset command, 12–19 ms (typical 15) before the host may access the
  chip; from power-on, 27–35 ms (typical 30).
- **SCK:** 62 MHz in SPI mode 0 or 3 is the chip's limit only (WCH CH394
  manual CH394DS1 V1.2, chapter 1, features list, p2: "SPI device interface up
  to 62 MHz"; VERIFIED, datasheet). The board
  link (traces, connector, MCU pins) is not measured, so the safe bound is the
  lower value: about 17 MHz, the upper value seen in use on the board link
  (MEDIUM), until the link is measured.
- **Version register (F2-Q2):** CHIPV at 0x0039, read-only (CH394DS1 V1.2,
  table 6-1 and §7.1.16; VERIFIED). Its value on the radio is **not known**
  (W5500 VERSIONR reads 0x04; do not rely on it). The documented software reset
  is MODE bit 7 (0x0000, §7.1.1); writing 0x0039 has no documented effect.
  The CH394 adds CHIP_CONFIG at 0x003E (IPv4/IPv6 select).
- **Multi-register frames:** one frame reads or writes N consecutive bytes,
  the offset advancing by 1 after each byte (CH394DS1 V1.2, §5.2.1, p5); the
  control byte holds only the block select, R/W and reserved bits, no length
  or mode field (table 5-1, pp5-6) (VERIFIED, datasheet). For a register read,
  table 10-4 (p35) asks at least 100 ns from the offset to the first data byte
  (tSC) and at least 100 ns between data bytes (tSR); after a register access
  the host waits tRI = 0.3·N − 0.3 us in IPv4 mode, N the number of data
  bytes, and accesses no other register within it (table 10-4 and its note 2)
  (VERIFIED, datasheet). CH394DS1 calls no register clear-on-read, but does not
  state that reads have no side effect, nor what a read of a reserved socket
  offset (0x14, 0x17–0x1D; table 6-2, p8) returns or does. So a single read
  from Sn_INT (0x02) through Sn_TX_WR1 (0x25) fits the frame format, but that
  it has no side effect, the reserved offsets included, is **not known**
  (`90-needs-hardware.md`).
- **PHY status:** the PHY configuration register PHY_CFG is at 0x002E, and its
  bit layout is the W5500's: bit 7 reset, bit 6 mode source, bits 5–3 mode,
  bit 2 duplex, bit 1 speed, bit 0 link (CH394DS1 V1.2, §7.1.15, table 7-6,
  pp13–14; VERIFIED, datasheet; the W5500 side is our comparison).
- **Port unreachable:** GINT bit 6 (UNREACH, RW1Z, enabled by GINTE bit 6);
  the address in UNIP 0x0028–0x002B and the port in UNPORT 0x002C–0x002D, both
  read-only, as on the W5500 (CH394DS1 V1.2, §7.1.7 table 7-2 pp11–12,
  §7.1.13–7.1.14 p13; VERIFIED, datasheet; the W5500 side is our comparison).
- **INT# pull-up (F2-Q4):** a board pull-up on PC13 is not known; use the
  MCU's internal pull-up unless one is found (`90-needs-hardware.md`).
- **Destination address of a received UDP datagram (F2-Q5):** the 8-byte
  header the CH394 puts before each received UDP datagram holds the source IP
  address, source port and length, and no destination (CH394DS1 V1.2, §12.2.4,
  p39; VERIFIED, datasheet). Whether the chip reports the destination anywhere
  else (unicast, directed or limited broadcast) is a test on the radio
  (`90-needs-hardware.md`).
- **SEND completion and CLOSE (F2-Q6):** SEND sends the data in the socket's
  transmit buffer (CH394DS1 V1.2, table 7-9, p16), and SEND_MAC (0x21, UDP
  only) sends to the address in Sn_DMAC without ARP (table 7-9, p16). With
  FARP (MODE bit 1) set, an ARP request goes before every UDP datagram
  (§7.1.1, table 7-1, pp10–11), and after an ARP Sn_DMAC holds its result
  (§7.2.6, p18) (all VERIFIED, datasheet). So in UDP mode SEND gets the peer's
  MAC address by ARP when it needs one (HIGH); when it ARPs again with FARP
  clear is not known. The documented send flow ends by waiting until Sn_CTRL
  reads 0x00, "command done" (§12.2.3, table 12-3, p39). Sn_INT bit 4
  (INT_SEND_SUC) is set when a SEND command completes, and bit 3 (INT_TIMEOUT)
  when an ARP times out (table 7-10, p17). RTIME (0x0019–0x001A, in 0.1 ms,
  default 2000 = 200 ms, rounded down to a multiple of 1000) is the ARP and TCP
  retransmission time (§7.1.11, p13), and RCN (0x001B, default 8) the number of
  unanswered retransmissions before the time-out interrupt (§7.1.12, p13).
  CLOSE (0x10) closes the socket directly (table 7-9, p16). These are VERIFIED,
  datasheet. RCN does not name ARP, so "ARP repeated up to RCN times before
  INT_TIMEOUT" is HIGH, and whether that is 8 or 9 repeats is open. From the
  defaults an ARP that gets no answer can hold a SEND for about 1.8 to 2.0 s
  (9 or 10 RTIME periods; our arithmetic, not a datasheet figure).
  **Not known:** whether Sn_CTRL reading 0x00 after SEND means the frame has
  left or only that the command was taken; how long a SEND takes, with or
  without ARP; and what CLOSE does to a SEND still under way (in its ARP
  phase, or before the frame has left). CH394DS1 says nothing on the last
  point. New firmware therefore MUST NOT CLOSE or re-open a socket after a
  SEND until INT_SEND_SUC or INT_TIMEOUT is set for it, and MUST treat a SEND
  ended by INT_TIMEOUT as a lost datagram. If neither comes within a bound the
  firmware sets (a product choice), it MUST treat the chip as not responding,
  reset it by MODE bit 7 (the software reset, §7.1.1) instead of a CLOSE, and
  count the datagram as lost. These rules are the safe assumption, not a fact
  (`90-needs-hardware.md`).
  After a software reset (MODE bit 7, self-clearing) the host may access the
  chip 12–19 ms after the command (typical 15; table 10-6, p36; VERIFIED,
  datasheet). Whether that reset also resets the PHY, so that the Ethernet
  link drops and is negotiated again, and for how long, is **not known**:
  CH394DS1 does not say, and the PHY has its own reset bit (PHY_CFG bit 7,
  table 7-6, pp13–14). Also not known: whether the software reset restores
  PHY_CFG bits 6–3 (the PHY mode is taken from the PMOD pins at power-on or
  at an RSTB reset, p14; a mode set through bits 6–3 may or may not survive
  MODE bit 7). New firmware therefore MUST treat the link as down
  after a software reset until PHY_CFG bit 0 shows it up again
  (`90-needs-hardware.md`).
- **Interrupt and receive-buffer behaviour (F2-Q7 to F2-Q10; gate 623 N3,
  2 Jan 2027):** four questions for CH394DS1, **not answered here**. The
  emulator's CH394 model takes each as the W5500 behaves (the register map is
  the W5500's, as above), so each is PROBABLE on W5500 compatibility, an
  analogy and not a CH394 fact, until CH394DS1 answers it:
  - **F2-Q7:** does a socket's Sn_INT bit stay set until the host clears it
    (write 1), whatever happens after it was set?
  - **F2-Q8:** is INT# (PC13, active low) asserted as a level for as long as
    any enabled interrupt bit is set (GINT with GINTE, SINT with SINTE, and
    Sn_INT with Sn_INTE), so that a further event while INT# is already low
    makes no new falling edge?
  - **F2-Q9:** in UDP mode, is a socket's receive space freed when the host
    gives RECV after moving Sn_RX_RD, and not already at the Sn_RX_RD write?
  - **F2-Q10:** in UDP mode, does the chip take a unicast datagram only when
    its destination IP address is SIPR, and drop any other unicast before the
    sockets (broadcasts apart)?
  (`90-needs-hardware.md`.)
- Network behaviour (addressing, ports, protocols) is defined by the product
  spec, not here.
