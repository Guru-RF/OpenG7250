// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! Driver for the WCH CH394 Ethernet controller of the G7250 Main, in UDP mode.
//!
//! Sources: [HIS] HIS 40 (from WCH's CH394DS1 V1.2; wording since `13c95b3c`): CH394 on SPI6,
//! mode 0, 8-bit, MSB first, CS# PG15, RST# PB5, INT# PC13; the CH394 holds the MAC address in its
//! own register set. Register addresses, frame format and socket commands: the public WIZnet
//! W5500 datasheet (V1.0.x, sections 2.2 "SPI frame", 3 "Register and memory organization", 4
//! "Register descriptions"), whose register map the CH394's matches by our own comparison (HIS
//! 40; CH394DS1 does not name the W5500).
//! Points where the CH394 may differ are marked `CH394?` and listed in the HIS questions.
//!
//! Generic over a blocking `embedded_hal::spi::SpiDevice` (the device owns CS#), so the protocol
//! is tested on the host against a register model (`tests/model.rs`).
#![cfg_attr(not(test), no_std)]

use embedded_hal::spi::{Operation, SpiDevice};

/// Block select bits of the control byte (W5500 section 2.2.2).
pub mod bsb {
    pub const COMMON: u8 = 0b00000;
    pub const fn sock_reg(n: u8) -> u8 {
        n * 4 + 1
    }
    pub const fn sock_tx(n: u8) -> u8 {
        n * 4 + 2
    }
    pub const fn sock_rx(n: u8) -> u8 {
        n * 4 + 3
    }
}

/// Common registers (W5500 section 4.1).
pub mod common {
    pub const MR: u16 = 0x0000;
    pub const GAR: u16 = 0x0001;
    pub const SUBR: u16 = 0x0005;
    pub const SHAR: u16 = 0x0009;
    pub const SIPR: u16 = 0x000F;
    pub const IR: u16 = 0x0015;
    /// GINTE ([CH394] 7.1.8): global interrupt enables.
    pub const GINTE: u16 = 0x0016;
    /// SINTE ([CH394] 7.1.10): socket interrupt enables, one bit per socket.
    pub const SINTE: u16 = 0x0018;
    pub const RTR: u16 = 0x0019;
    pub const RCR: u16 = 0x001B;
    pub const PHYCFGR: u16 = 0x002E;
    pub const VERSIONR: u16 = 0x0039;
    /// UNIP 0x0028-0x002B and UNPORT 0x002C-0x002D, read-only: the address and port of a received
    /// ICMP port unreachable (HIS 40; CH394DS1 V1.2 7.1.13-14).
    pub const UNIP: u16 = 0x0028;
    pub const UNPORT: u16 = 0x002C;
    /// IR bit 7: IP conflict (spec A1.6 C-4, A1.11a: "GINT IP_CONFLI").
    pub const IR_CONFLICT: u8 = 0x80;
    /// IR bit 6: ICMP port unreachable received (UNREACH, RW1Z, enabled by GINTE bit 6; HIS 40;
    /// CH394DS1 V1.2 7.1.7 table 7-2; spec B11.9, B11.10).
    pub const IR_UNREACH: u8 = 0x40;
}

/// The common interrupt flags taken by [`Ch394::take_irq`], with the address and port of a port
/// unreachable when its flag was set, read before the flags were cleared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Irq {
    pub flags: u8,
    pub unreach: Option<([u8; 4], u16)>,
}

/// Socket registers (W5500 section 4.2).
pub mod sock {
    pub const MR: u16 = 0x0000;
    pub const CR: u16 = 0x0001;
    pub const IR: u16 = 0x0002;
    pub const SR: u16 = 0x0003;
    pub const PORT: u16 = 0x0004;
    pub const DIPR: u16 = 0x000C;
    pub const DPORT: u16 = 0x0010;
    pub const RXBUF_SIZE: u16 = 0x001E;
    /// Sn_INTE ([CH394] 7.2.20): which Sn_INT events raise INT#.
    pub const INTE: u16 = 0x002C;
    /// Sn_INT bit 2 INT_RECV ([CH394] 7.2.3).
    pub const IR_RECV: u8 = 0x04;
    pub const TXBUF_SIZE: u16 = 0x001F;
    pub const TX_FSR: u16 = 0x0020;
    pub const TX_WR: u16 = 0x0024;
    pub const RX_RSR: u16 = 0x0026;
    pub const RX_RD: u16 = 0x0028;

    pub const MR_UDP: u8 = 0x02;
    /// Sn_MODE PMD 0100: MACRAW, socket 0 only ([CH394] 7.2.1, p.15; 12.2.7, p.40-41).
    pub const MR_MACRAW: u8 = 0x04;
    pub const SR_MACRAW: u8 = 0x42;
    pub const CR_OPEN: u8 = 0x01;
    pub const CR_CLOSE: u8 = 0x10;
    pub const CR_SEND: u8 = 0x20;
    pub const CR_RECV: u8 = 0x40;
    pub const SR_CLOSED: u8 = 0x00;
    pub const SR_UDP: u8 = 0x22;
    pub const IR_SENDOK: u8 = 0x10;
    pub const IR_TIMEOUT: u8 = 0x08;
}

/// Number of hardware sockets (spec B2.3: "all 8 CH394Q sockets").
pub const SOCKETS: u8 = 8;

/// Whether the 2-byte length before a MACRAW frame counts its own 2 bytes. [CH394] 12.2.7 does
/// not say; read as "no" from its table. To confirm on the radio (emulator model to follow).
pub const MACRAW_LEN_INCLUDES_HEADER: bool = false;
/// UDP receive header in the socket RX buffer: source IP (4), source port (2), length (2).
pub const UDP_HDR: usize = 8;

#[derive(Debug, PartialEq, Eq)]
pub enum Error<E> {
    Spi(E),
    /// The chip did not answer as expected (version register, or a socket did not open).
    NoChip(u8),
    SocketState(u8),
    /// The datagram does not fit into the free TX buffer, or is larger than a TX buffer.
    TooLarge,
    /// SEND ended with a timeout (ARP for the destination failed).
    SendTimeout,
    /// The previous SEND on this socket had not ended within `send_wait_polls` (its ARP still
    /// under way): this datagram was not sent, and is counted in `dropped_busy`.
    Busy,
    /// Polling a command or flag gave up.
    Stuck,
    /// CLOSE refused: the socket's last SEND has not ended (neither SEND_OK nor TIMEOUT). [HIS]
    /// HIS 40 (`8de5214c`, F2-Q6): what CLOSE does to a SEND still under way is not known, so new
    /// firmware MUST NOT close or re-open a socket before either; the caller waits, and past its
    /// own bound resets the chip ([`Ch394::soft_reset`]) instead.
    SendUnderWay,
}

/// The net loop's pause after `Stuck` from a socket read, ms: a counter that would not hold still
/// (a flood of short frames) or a command not taken. Short: the loop reads again at the next pass,
/// and the stall plus this pause stay inside the DRDY ring (fw-m2's H2 on b8425c86; net.rs).
pub const RECV_STUCK_PAUSE_MS: u64 = 1;
/// The net loop's pause after any other error from a socket read (a bus failure), ms.
pub const RECV_FAULT_PAUSE_MS: u64 = 100;

impl<E> Error<E> {
    /// The net loop's pause after this error from a socket read: [`RECV_STUCK_PAUSE_MS`] for
    /// `Stuck`, [`RECV_FAULT_PAUSE_MS`] for the rest (fw-m2's H2 on b8425c86).
    pub const fn recv_pause_ms(&self) -> u64 {
        match self {
            Error::Stuck => RECV_STUCK_PAUSE_MS,
            _ => RECV_FAULT_PAUSE_MS,
        }
    }
}

/// Link state from PHYCFGR (W5500 section 4.1: bit 0 LNK, bit 1 SPD 100, bit 2 DPX full).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Link {
    pub up: bool,
    pub mbit_100: bool,
    pub full_duplex: bool,
}

impl Link {
    pub fn from_phycfgr(v: u8) -> Self {
        Self { up: v & 1 != 0, mbit_100: v & 2 != 0, full_duplex: v & 4 != 0 }
    }
    /// Speed in Mbit/s for `LINK_STATUS` [15:0] (B8, Table B8-2); 0 = link down.
    pub fn speed(&self) -> u16 {
        match (self.up, self.mbit_100) {
            (false, _) => 0,
            (true, true) => 100,
            (true, false) => 10,
        }
    }
}

/// A received datagram's header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Datagram {
    pub src_ip: [u8; 4],
    pub src_port: u16,
    /// Bytes copied into the caller's buffer.
    pub len: usize,
    /// Bytes of the datagram that did not fit and were dropped.
    pub truncated: usize,
}

/// The value the version register holds on a W5500 (W5500 section 4.1, VERSIONR = 0x04).
/// On the CH394 it is CHIPV at 0x0039, read-only, value on the radio not known ([HIS] HIS 40,
/// `d199d33`); the driver accepts any value except the ones an absent or held-in-reset chip
/// reads (0x00, 0xFF).
pub const W5500_VERSION: u8 = 0x04;

/// Address, netmask and gateway, as [`Ch394::set_ip`] takes them ([`Ch394::ip_config`]).
pub type IpConfig = ([u8; 4], [u8; 4], [u8; 4]);

/// An SPI device that can leave the data of a write going out (a DMA transfer) and close the
/// transaction at a later call, so that the caller works meanwhile ([`Ch394::udp_send_deferred`]:
/// the next DDC0 packet is packed while the last one's 1444 bytes go to the chip; fw-m4's item
/// (a) of the 192 kS/s budget, openg7250 12 Dec). The defaults write at once.
pub trait DeferredWrite: SpiDevice {
    /// `head`, then `data`, the chip select held over both. Ok(true): `data` is still going out
    /// and the transaction stays open until [`DeferredWrite::finish_write`]; Ok(false): done and
    /// closed. The device takes no other transaction before `finish_write`.
    fn start_write(&mut self, head: &[u8], data: &[u8]) -> Result<bool, Self::Error> {
        self.transaction(&mut [Operation::Write(head), Operation::Write(data)]).map(|()| false)
    }

    /// Wait for the data [`DeferredWrite::start_write`] left going out, and close its
    /// transaction. Nothing to do when none is open.
    fn finish_write(&mut self) -> Result<(), Self::Error> {
        Ok(())
    }
}

/// An SPI device that can leave the data of a read coming in (a DMA transfer into its own buffer)
/// and hand it over at a later call, so that the caller works meanwhile ([`Ch394::udp_recv_start`]:
/// keyed beside a DUC stream, a DUC I&Q datagram is handled while the next one's 1444 bytes come
/// from the chip; fw-m4's item 3 on emu's proving rerun on 2a89969e, gate review 172). The
/// defaults read at once in [`DeferredRead::finish_read`], in one transaction, as `read` does.
pub trait DeferredRead: DeferredWrite {
    /// `head`, then `len` bytes read (zeros sent) into the device's own buffer, the chip select
    /// held over both. Ok(true): the bytes are still coming in and the transaction stays open
    /// until [`DeferredRead::finish_read`] or [`DeferredRead::abort_read`]; Ok(false): nothing
    /// started, `finish_read` reads them. The device takes no other transaction before then.
    fn start_read(&mut self, head: &[u8], len: usize) -> Result<bool, Self::Error> {
        let _ = (head, len);
        Ok(false)
    }

    /// The bytes of the read [`DeferredRead::start_read`] left coming in, into `out` (the read's
    /// length), and its transaction closed. With none started: `head`, then `out` read now, in
    /// one transaction.
    fn finish_read(&mut self, head: &[u8], out: &mut [u8]) -> Result<(), Self::Error> {
        self.transaction(&mut [Operation::Write(head), Operation::Read(out)])
    }

    /// A read [`DeferredRead::start_read`] left coming in ends unused, its transaction closed.
    /// Nothing to do when none is open.
    fn abort_read(&mut self) -> Result<(), Self::Error> {
        Ok(())
    }
}

/// A datagram whose data [`Ch394::udp_recv_start`] left coming in. It holds the driver, so no
/// other access to the chip can come before [`RecvPending::finish`]: the transcript on the bus is
/// that of [`Ch394::udp_recv`], in the same order, only the time between the data and the RX_RD
/// write longer. Dropped without `finish`, the read ends unused and the datagram stays in the
/// chip (RX_RD not moved, no RECV), to be read again.
pub struct RecvPending<'a, S: DeferredRead> {
    chip: &'a mut Ch394<S>,
    n: u8,
    head: [u8; 3],
    new_rd: u16,
    d: Datagram,
    done: bool,
}

impl<S: DeferredRead> RecvPending<'_, S> {
    /// The datagram's header (its source, and `len`: the bytes [`RecvPending::finish`] gives).
    pub fn datagram(&self) -> Datagram {
        self.d
    }

    /// The data into `out[..len]`, then RX_RD and RECV, as [`Ch394::udp_recv`] ends. A failed
    /// transfer leaves the datagram in the chip (as a failed read in `udp_recv` does).
    pub fn finish(mut self, out: &mut [u8]) -> Result<Datagram, Error<S::Error>> {
        self.done = true;
        let n = self.n;
        if self.d.len > 0 {
            self.chip.spi.finish_read(&self.head, &mut out[..self.d.len]).map_err(Error::Spi)?;
        }
        self.chip.write(bsb::sock_reg(n), sock::RX_RD, &self.new_rd.to_be_bytes())?;
        self.chip.command(n, sock::CR_RECV)?;
        Ok(self.d)
    }
}

impl<S: DeferredRead> Drop for RecvPending<'_, S> {
    fn drop(&mut self) {
        if !self.done {
            let _ = self.chip.spi.abort_read();
        }
    }
}

/// A poll this long counts in [`Ch394::long_polls`]: 50 reads, about 0.5 ms at about 10 us a read
/// (16 MHz SPI), a quarter of the net task's bound (g7250_radio::ddc::CHIP_POLL_LIMIT, 200).
pub const LONG_POLL_READS: u32 = 50;

pub struct Ch394<S> {
    spi: S,
    /// A datagram whose data is still going into socket `.0`'s transmit buffer
    /// ([`Ch394::udp_send_deferred`]): `.1` is its new TX_WR. The next access to the chip
    /// completes it first: the data's end, TX_WR, then SEND ([`Ch394::complete`]).
    deferred: Option<(u8, u16)>,
    /// Socket buffer size in KiB per socket, RX and TX (default 2 KiB each, W5500 section 4.2).
    buf_kib: [u8; SOCKETS as usize],
    /// Bound on polling loops (each iteration one SPI transaction).
    pub poll_limit: u32,
    /// A SEND is under way on the socket; the next send waits for its end first.
    pending: [bool; SOCKETS as usize],
    /// Bound on that wait, in status reads (one SPI transaction each, about 10 us at 16 MHz).
    /// Never the full `poll_limit`: an ARP to a host that is gone takes RTIME x RCN (default
    /// 200 ms x 8, [CH394] 7.1.11-12), which would stall the caller (0054).
    pub send_wait_polls: u32,
    /// Datagrams not sent because the previous send on their socket had not ended.
    pub dropped_busy: [u32; SOCKETS as usize],
    /// Polls bounded by `poll_limit` (a command taken, a 16-bit counter read stable) that took
    /// [`LONG_POLL_READS`] reads or more, `Stuck` included: a chip-side stall, told apart from
    /// CPU load in a run's load line (keyed 48's P3, openg7250's go). A diagnostic only.
    pub long_polls: u32,
    /// Datagrams handed to the chip and lost ([HIS] HIS 40, `8de5214c`): a SEND ended by
    /// TIMEOUT, or one still under way at a software reset.
    pub lost: [u32; SOCKETS as usize],
    /// SENDs issued per socket (wrapping): a caller that watches a socket's last SEND tells a
    /// new one from the same one still under way (fw-m2's B2 on fb569f9d).
    pub sends: [u32; SOCKETS as usize],
    /// Datagrams [`Ch394::udp_send_deferred`] accepted whose data's transfer then failed: never
    /// sent (no TX_WR, no SEND), also counted in `lost`. The caller that took the accept as a
    /// send reads this to count the loss as its own (the DDC0 path: B11.7; fw-m2's E2).
    pub failed_deferred: [u32; SOCKETS as usize],
    /// SENDs ended by TIMEOUT (an unanswered ARP), per socket, wrapping, whoever read the flag:
    /// a send behind it (which then returns `Err(SendTimeout)` for its own datagram sent) or
    /// [`Ch394::send_done`] (the net loop's send watch). Also counted in `lost`. A caller that
    /// counts its own losses reads [`Ch394::accepted_lost`] (fw-m2's T1 on a9384502).
    pub timeouts: [u32; SOCKETS as usize],
    /// The destination (Sn_DIPR, Sn_DPORT) each socket holds as this driver last wrote it, or
    /// None when not known (never written, or a socket open, close or soft reset since):
    /// [`Ch394::udp_send_deferred`] writes them only when the destination changes.
    ///
    /// This assumes the chip never writes Sn_DIPR or Sn_DPORT itself in UDP mode (on a receive,
    /// on ARP; fw-m2's H1 on ba4165fa). It is not proven: HIS 40 (his/next 447ddb9e) is silent on
    /// it, and what it cites puts a received datagram's source into the receive buffer's header
    /// and an ARP result into Sn_DMAC, neither into Sn_DIPR or Sn_DPORT. It is open as HIS-21
    /// (his/next 40d38eb1). If the chip did write them, a datagram could go to the address it
    /// wrote. Only `write_dest` names the two registers (a layout guard
    /// in crates/layout/tests/forbidden.rs).
    dest: [Option<([u8; 4], u16)>; SOCKETS as usize],
}

impl<S: DeferredWrite> Ch394<S> {
    pub fn new(spi: S) -> Self {
        Self { spi, deferred: None, buf_kib: [2; SOCKETS as usize], poll_limit: 100_000, pending: [false; SOCKETS as usize], send_wait_polls: 100, dropped_busy: [0; SOCKETS as usize], long_polls: 0, lost: [0; SOCKETS as usize], sends: [0; SOCKETS as usize], failed_deferred: [0; SOCKETS as usize], timeouts: [0; SOCKETS as usize], dest: [None; SOCKETS as usize] }
    }

    /// The software reset, MODE bit 7 ([HIS] HIS 40: CH394DS1 V1.2 §7.1.1), for a chip that does
    /// not end a SEND within the firmware's bound (HIS 40 `8de5214c`: instead of a CLOSE). Every
    /// SEND still under way is counted lost; returns how many. The chip's registers then hold
    /// their reset values (socket buffers 2 KiB each, as `buf_kib` is set back to): the caller
    /// sets the chip up again. How long the reset takes is not in the HIS.
    pub fn soft_reset(&mut self) -> Result<u32, Error<S::Error>> {
        // The reset first: a failed write resets nothing and counts nothing (fw-m2's nit on
        // fb569f9d), and the caller says so.
        self.write(bsb::COMMON, common::MR, &[0x80])?;
        let mut n = 0;
        for s in 0..SOCKETS as usize {
            if core::mem::take(&mut self.pending[s]) {
                self.lost[s] = self.lost[s].saturating_add(1);
                n += 1;
            }
        }
        self.buf_kib = [2; SOCKETS as usize];
        self.dest = [None; SOCKETS as usize];
        Ok(n)
    }

    /// The address, netmask and gateway the chip holds (SIPR, SUBR, GAR), as [`Self::set_ip`]
    /// takes them: to set them again after [`Self::soft_reset`].
    pub fn ip_config(&mut self) -> Result<IpConfig, Error<S::Error>> {
        let (mut ip, mut mask, mut gw) = ([0u8; 4], [0u8; 4], [0u8; 4]);
        self.read(bsb::COMMON, common::SIPR, &mut ip)?;
        self.read(bsb::COMMON, common::SUBR, &mut mask)?;
        self.read(bsb::COMMON, common::GAR, &mut gw)?;
        Ok((ip, mask, gw))
    }

    pub fn release(self) -> S {
        self.spi
    }

    fn ctrl(block: u8, write: bool) -> u8 {
        (block << 3) | ((write as u8) << 2) // OM = 00, variable data length mode
    }

    /// The datagram [`Ch394::udp_send_deferred`] left with its data going out: wait for the
    /// data, then TX_WR and SEND, in the order of a plain [`Ch394::udp_send`]. Every access to
    /// the chip does this first, so no register is read or written while the data is still going
    /// in; the caller may also call it before it sleeps. If the data's transfer failed, the
    /// datagram is not sent (no TX_WR, no SEND) and is counted in `lost` and `failed_deferred`,
    /// and Ok is returned: the access that came here goes ahead, not failed by an earlier
    /// datagram's transfer (fw-m2's E1; a soft reset then still runs). If the TX_WR or SEND write
    /// fails, the datagram is counted the same way and that error is returned (fw-m2's F1).
    pub fn complete(&mut self) -> Result<(), Error<S::Error>> {
        let Some((n, wr)) = self.deferred.take() else { return Ok(()) };
        if self.spi.finish_write().is_err() {
            self.lost[n as usize] = self.lost[n as usize].saturating_add(1);
            self.failed_deferred[n as usize] = self.failed_deferred[n as usize].wrapping_add(1);
            return Ok(());
        }
        // A failed TX_WR or SEND write: the datagram is not known sent, and no SEND is under way
        // for the driver; it is lost, counted as a failed transfer is, and the error returned
        // (fw-m2's F1 on 223fd17d).
        let issued = match self.write(bsb::sock_reg(n), sock::TX_WR, &wr.to_be_bytes()) {
            Ok(()) => self.issue_send(n),
            Err(e) => Err(e),
        };
        if let Err(e) = issued {
            self.lost[n as usize] = self.lost[n as usize].saturating_add(1);
            self.failed_deferred[n as usize] = self.failed_deferred[n as usize].wrapping_add(1);
            return Err(e);
        }
        Ok(())
    }

    /// SEND on socket `n`, counted in `sends` and under way (`pending`) once its command write
    /// went to the chip, also when Sn_CR did not read 0 within `poll_limit`: how long the chip
    /// holds Sn_CR after a SEND is not in the HIS (HIS 40 F2-Q6; an ARP to a host that is gone
    /// may hold it about 2 s), so such a SEND is taken as under way, not as lost. Its end is
    /// SEND_OK, TIMEOUT (lost) or the caller's soft reset past its bound (lost), and until then
    /// no SEND or CLOSE follows on the socket (HIS 40). A failed command write is returned, no
    /// SEND made (fw-m2's H1 on b8425c86).
    /// Any error after a good command write (Stuck, or a failed read of Sn_CR) is under way the
    /// same way: the chip may have taken the SEND (fw-m2's N1 on f56be006).
    fn issue_send(&mut self, n: u8) -> Result<(), Error<S::Error>> {
        self.write(bsb::sock_reg(n), sock::CR, &[sock::CR_SEND])?;
        let _ = self.command_taken(n);
        self.pending[n as usize] = true;
        self.sends[n as usize] = self.sends[n as usize].wrapping_add(1);
        Ok(())
    }

    /// Datagrams on socket `n` a send took (Ok, or `Err(SendTimeout)`, which reports an earlier
    /// one) and that were lost after it: `failed_deferred` and `timeouts`, wrapping, as one
    /// running count. The DDC0 path counts each increase as a packet lost, in rx_lost and byte 30
    /// bit [0] (B11.7; `Ddc0::failed_sends`), whichever read found the TIMEOUT (fw-m2's T1 on
    /// a9384502). Not in it: a SEND under way at a soft reset (in `lost` only). The reset takes
    /// the link as down and ends the session at once (net.rs chip_reset_link_down; B5.8), so that
    /// packet is the ended session's last and is not counted in rx_lost.
    pub fn accepted_lost(&self, n: u8) -> u32 {
        self.failed_deferred[n as usize].wrapping_add(self.timeouts[n as usize])
    }

    /// Whether the driver holds a SEND on socket `n` as under way (no SEND_OK or TIMEOUT seen
    /// yet), without asking the chip: the net loop asks [`Self::send_done`] only for these.
    pub fn send_pending(&self, n: u8) -> bool {
        self.pending[n as usize]
    }

    pub fn read(&mut self, block: u8, addr: u16, buf: &mut [u8]) -> Result<(), Error<S::Error>> {
        self.complete()?;
        let h = [(addr >> 8) as u8, addr as u8, Self::ctrl(block, false)];
        self.spi.transaction(&mut [Operation::Write(&h), Operation::Read(buf)]).map_err(Error::Spi)
    }

    pub fn write(&mut self, block: u8, addr: u16, data: &[u8]) -> Result<(), Error<S::Error>> {
        self.complete()?;
        let h = [(addr >> 8) as u8, addr as u8, Self::ctrl(block, true)];
        self.spi.transaction(&mut [Operation::Write(&h), Operation::Write(data)]).map_err(Error::Spi)
    }

    pub fn read_u8(&mut self, block: u8, addr: u16) -> Result<u8, Error<S::Error>> {
        let mut b = [0u8; 1];
        self.read(block, addr, &mut b)?;
        Ok(b[0])
    }

    /// The sockets of `mask` that hold received data (Sn_RX_RS not 0), as a bit mask. The net
    /// loop asks this before it sleeps: whether the chip raises INT# again for a datagram left in
    /// a buffer after its RECV flag was cleared is not stated in CH394DS1, so the loop does not
    /// rely on it.
    // Out of line (the flash budget; paired with 0152 (a) and (b1), openg7250's (a) on f3857a77).
    #[inline(never)]
    pub fn rx_pending(&mut self, mask: u8) -> Result<u8, Error<S::Error>> {
        let mut out = 0;
        for n in 0..8u8 {
            if mask & (1 << n) != 0 && self.read_u16(bsb::sock_reg(n), sock::RX_RSR)? != 0 {
                out |= 1 << n;
            }
        }
        Ok(out)
    }

    /// 16-bit counters change while being read; read until two reads agree (W5500 section 4.2,
    /// Sn_TX_FSR and Sn_RX_RSR notes).
    pub fn read_u16_stable(&mut self, block: u8, addr: u16) -> Result<u16, Error<S::Error>> {
        let mut prev = self.read_u16(block, addr)?;
        for i in 0..self.poll_limit {
            let v = self.read_u16(block, addr)?;
            if v == prev {
                self.note_poll(i + 2);
                return Ok(v);
            }
            prev = v;
        }
        self.note_poll(self.poll_limit.saturating_add(1));
        Err(Error::Stuck)
    }

    pub fn read_u16(&mut self, block: u8, addr: u16) -> Result<u16, Error<S::Error>> {
        let mut b = [0u8; 2];
        self.read(block, addr, &mut b)?;
        Ok(u16::from_be_bytes(b))
    }

    /// Check that a chip answers; returns the version register.
    pub fn probe(&mut self) -> Result<u8, Error<S::Error>> {
        let v = self.read_u8(bsb::COMMON, common::VERSIONR)?;
        if v == 0x00 || v == 0xFF { Err(Error::NoChip(v)) } else { Ok(v) }
    }

    /// The MAC address the chip holds (HIS 40: provided by the CH394 in its own register set;
    /// the firmware does not write it).
    pub fn mac(&mut self) -> Result<[u8; 6], Error<S::Error>> {
        let mut m = [0u8; 6];
        self.read(bsb::COMMON, common::SHAR, &mut m)?;
        Ok(m)
    }

    pub fn link(&mut self) -> Result<Link, Error<S::Error>> {
        Ok(Link::from_phycfgr(self.read_u8(bsb::COMMON, common::PHYCFGR)?))
    }

    /// Set the address, netmask and gateway (C-1, A1.6).
    pub fn set_ip(&mut self, ip: [u8; 4], mask: [u8; 4], gw: [u8; 4]) -> Result<(), Error<S::Error>> {
        self.write(bsb::COMMON, common::GAR, &gw)?;
        self.write(bsb::COMMON, common::SUBR, &mask)?;
        self.write(bsb::COMMON, common::SIPR, &ip)
    }

    /// INT# on received datagrams of the sockets in `mask` ([CH394] 7.1.8-10), on an IP
    /// conflict and on a port unreachable; the other global sources stay polled through
    /// [`Self::take_irq`].
    pub fn enable_recv_interrupts(&mut self, mask: u8) -> Result<(), Error<S::Error>> {
        // IP conflict (GINT bit 7, [CH394] 7.1.7-8) and port unreachable (GINT bit 6, GINTE bit 6;
        // HIS 40) raise INT# too, so the net loop need not poll for them; take_irq clears them.
        self.write(bsb::COMMON, common::GINTE, &[common::IR_CONFLICT | common::IR_UNREACH])?;
        self.write(bsb::COMMON, common::SINTE, &[mask])
    }

    /// Read and clear the common interrupt flags; returns them. With UNREACH set, UNIP and
    /// UNPORT are read first, before the flags are cleared (T-B11-09).
    pub fn take_irq(&mut self) -> Result<Irq, Error<S::Error>> {
        let v = self.read_u8(bsb::COMMON, common::IR)?;
        let mut unreach = None;
        if v & common::IR_UNREACH != 0 {
            let mut a = [0u8; 6];
            self.read(bsb::COMMON, common::UNIP, &mut a)?;
            unreach = Some(([a[0], a[1], a[2], a[3]], u16::from_be_bytes([a[4], a[5]])));
        }
        if v != 0 {
            self.write(bsb::COMMON, common::IR, &[v])?;
        }
        Ok(Irq { flags: v, unreach })
    }

    /// Set the receive and transmit buffer of every socket, in KiB: any value 0-16, each
    /// direction 16 KiB in total ([CH394] 7.2.12, 7.2.13, p.19: Sn_RXBUF_SIZE, Sn_TXBUF_SIZE,
    /// 1 KiB blocks given out in socket order). Set before the sockets open. Use powers of two:
    /// the 16-bit socket pointers wrap at 65536, and how a wrap maps onto a buffer whose size
    /// does not divide 65536 is not documented.
    pub fn set_buffers(&mut self, rx: [u8; SOCKETS as usize], tx: [u8; SOCKETS as usize]) -> Result<(), Error<S::Error>> {
        let sum = |k: &[u8; SOCKETS as usize]| k.iter().map(|&k| k as u32).sum::<u32>();
        if sum(&rx) > 16 || sum(&tx) > 16 || rx.iter().chain(tx.iter()).any(|&k| k > 16) {
            return Err(Error::TooLarge);
        }
        for n in 0..SOCKETS {
            self.write(bsb::sock_reg(n), sock::RXBUF_SIZE, &[rx[n as usize]])?;
            self.write(bsb::sock_reg(n), sock::TXBUF_SIZE, &[tx[n as usize]])?;
        }
        self.buf_kib = tx;
        Ok(())
    }

    fn command(&mut self, n: u8, cmd: u8) -> Result<(), Error<S::Error>> {
        self.write(bsb::sock_reg(n), sock::CR, &[cmd])?;
        self.command_taken(n)
    }

    /// Poll Sn_CR of socket `n` until it reads 0 (the command written is taken), at most
    /// `poll_limit` reads.
    fn command_taken(&mut self, n: u8) -> Result<(), Error<S::Error>> {
        // The command register reads 0 when the command has been taken (W5500 section 4.2).
        for i in 0..self.poll_limit {
            if self.read_u8(bsb::sock_reg(n), sock::CR)? == 0 {
                self.note_poll(i + 1);
                return Ok(());
            }
        }
        self.note_poll(self.poll_limit);
        Err(Error::Stuck)
    }

    /// A poll bounded by `poll_limit` ended after `reads` reads: counted in `long_polls` from
    /// [`LONG_POLL_READS`] on.
    fn note_poll(&mut self, reads: u32) {
        if reads >= LONG_POLL_READS {
            self.long_polls = self.long_polls.wrapping_add(1);
        }
    }

    /// Open socket `n` as UDP on local `port`. Broadcast reception stays enabled (needed for
    /// discovery to 255.255.255.255 and to the directed broadcast, B3.2).
    pub fn udp_open(&mut self, n: u8, port: u16) -> Result<(), Error<S::Error>> {
        self.udp_close(n)?;
        self.dest[n as usize] = None;
        self.write(bsb::sock_reg(n), sock::MR, &[sock::MR_UDP])?;
        self.write(bsb::sock_reg(n), sock::PORT, &port.to_be_bytes())?;
        self.command(n, sock::CR_OPEN)?;
        let sr = self.read_u8(bsb::sock_reg(n), sock::SR)?;
        if sr != sock::SR_UDP {
            return Err(Error::SocketState(sr));
        }
        // Only a received datagram raises INT# for this socket: SEND_OK and TIMEOUT, cleared
        // lazily by the next send, must not hold INT# low.
        self.write(bsb::sock_reg(n), sock::INTE, &[sock::IR_RECV])
    }

    /// Close socket `n`, only once its last SEND has ended ([HIS] HIS 40, `8de5214c`: no CLOSE
    /// before SEND_OK or TIMEOUT; a TIMEOUT is a lost datagram, counted in `lost`). One status
    /// read: `Err(SendUnderWay)` while it has not, and the socket stays open. Every open closes
    /// first through this, so a re-open waits too.
    pub fn udp_close(&mut self, n: u8) -> Result<(), Error<S::Error>> {
        match self.poll_send(n, 1) {
            Ok(true) | Err(Error::SendTimeout) => {}
            Ok(false) => return Err(Error::SendUnderWay),
            Err(e) => return Err(e),
        }
        self.dest[n as usize] = None;
        self.command(n, sock::CR_CLOSE)?;
        self.write(bsb::sock_reg(n), sock::IR, &[0xFF])
    }

    /// Receive one datagram from socket `n` into `buf`, if one is waiting.
    pub fn udp_recv(&mut self, n: u8, buf: &mut [u8]) -> Result<Option<Datagram>, Error<S::Error>> {
        Ok(self.udp_recv_tail(n, buf, 0, &mut [])?.map(|(d, _)| d))
    }

    /// [`Ch394::udp_recv`], and `tail.len()` bytes from the datagram's offset `tail_at` into
    /// `tail` when the datagram holds them past what `buf` took: one more read of the receive
    /// buffer at that offset, not the bytes between (a High Priority packet's byte 1443 next to
    /// its first 346 bytes; 0101, 0054). The bool says whether the tail was read.
    pub fn udp_recv_tail(&mut self, n: u8, buf: &mut [u8], tail_at: usize, tail: &mut [u8]) -> Result<Option<(Datagram, bool)>, Error<S::Error>> {
        let avail = self.read_u16_stable(bsb::sock_reg(n), sock::RX_RSR)? as usize;
        if avail < UDP_HDR {
            return Ok(None);
        }
        // Clear INT_RECV before reading: a datagram that arrives while this one is read sets it
        // again, so INT# is never left high with an unread arrival behind it.
        self.write(bsb::sock_reg(n), sock::IR, &[sock::IR_RECV])?;
        let rd = self.read_u16(bsb::sock_reg(n), sock::RX_RD)?;
        let mut h = [0u8; UDP_HDR];
        self.read(bsb::sock_rx(n), rd, &mut h)?;
        let len = u16::from_be_bytes([h[6], h[7]]) as usize;
        let take = len.min(buf.len());
        // The RX buffer address wraps at 16 bits; the chip maps it onto the socket buffer.
        let data_at = rd.wrapping_add(UDP_HDR as u16);
        if take > 0 {
            self.read(bsb::sock_rx(n), data_at, &mut buf[..take])?;
        }
        let got_tail = !tail.is_empty() && tail_at >= take && tail_at + tail.len() <= len;
        if got_tail {
            self.read(bsb::sock_rx(n), data_at.wrapping_add(tail_at as u16), tail)?;
        }
        let new_rd = data_at.wrapping_add(len as u16);
        self.write(bsb::sock_reg(n), sock::RX_RD, &new_rd.to_be_bytes())?;
        self.command(n, sock::CR_RECV)?;
        Ok(Some((
            Datagram {
                src_ip: [h[0], h[1], h[2], h[3]],
                src_port: u16::from_be_bytes([h[4], h[5]]),
                len: take,
                truncated: len - take,
            },
            got_tail,
        )))
    }

    /// Open socket 0 in MACRAW mode ([CH394] 12.2.7): every Ethernet frame, MAC filter off
    /// (Sn_MODE bit 7 = 0), broadcasts not masked (bit 6 = 0). Only socket 0 can do this.
    pub fn macraw_open(&mut self) -> Result<(), Error<S::Error>> {
        self.udp_close(0)?;
        self.write(bsb::sock_reg(0), sock::MR, &[sock::MR_MACRAW])?;
        self.command(0, sock::CR_OPEN)?;
        let sr = self.read_u8(bsb::sock_reg(0), sock::SR)?;
        if sr != sock::SR_MACRAW {
            return Err(Error::SocketState(sr));
        }
        Ok(())
    }

    /// One raw frame from socket 0 in MACRAW, if one is waiting: [CH394] 12.2.7 puts a 2-byte
    /// length before each frame. Read here as the length of the frame alone; the datasheet's
    /// table (p.41, "packet length 2 Byte, data N Byte") does not say whether it counts itself
    /// ([`MACRAW_LEN_INCLUDES_HEADER`]). Returns the frame length copied.
    pub fn macraw_recv(&mut self, buf: &mut [u8]) -> Result<Option<usize>, Error<S::Error>> {
        let avail = self.read_u16_stable(bsb::sock_reg(0), sock::RX_RSR)? as usize;
        if avail < 2 {
            return Ok(None);
        }
        let rd = self.read_u16(bsb::sock_reg(0), sock::RX_RD)?;
        let mut h = [0u8; 2];
        self.read(bsb::sock_rx(0), rd, &mut h)?;
        let raw = u16::from_be_bytes(h) as usize;
        let len = if MACRAW_LEN_INCLUDES_HEADER { raw.saturating_sub(2) } else { raw };
        let take = len.min(buf.len());
        let data_at = rd.wrapping_add(2);
        if take > 0 {
            self.read(bsb::sock_rx(0), data_at, &mut buf[..take])?;
        }
        self.write(bsb::sock_reg(0), sock::RX_RD, &data_at.wrapping_add(len as u16).to_be_bytes())?;
        self.command(0, sock::CR_RECV)?;
        Ok(Some(take))
    }

    /// Send one raw Ethernet frame (without FCS) from socket 0 in MACRAW.
    pub fn macraw_send(&mut self, frame: &[u8]) -> Result<(), Error<S::Error>> {
        if let Ok(false) = self.finish_send(0) {
            self.dropped_busy[0] = self.dropped_busy[0].saturating_add(1);
            return Err(Error::Busy);
        }
        let free = self.read_u16_stable(bsb::sock_reg(0), sock::TX_FSR)? as usize;
        if frame.len() > free {
            return Err(Error::TooLarge);
        }
        let wr = self.read_u16(bsb::sock_reg(0), sock::TX_WR)?;
        self.write(bsb::sock_tx(0), wr, frame)?;
        self.write(bsb::sock_reg(0), sock::TX_WR, &wr.wrapping_add(frame.len() as u16).to_be_bytes())?;
        self.issue_send(0)
    }

    /// Wait for the end of a SEND under way on socket `n` (SEND_OK or TIMEOUT).
    /// Wait, at most `send_wait_polls` status reads, for the end of the SEND under way on socket
    /// `n`. Ok(true): no send under way any more; Ok(false): still under way.
    fn finish_send(&mut self, n: u8) -> Result<bool, Error<S::Error>> {
        self.poll_send(n, self.send_wait_polls.max(1))
    }

    /// Whether the last SEND on socket `n` has ended, from one status read (no wait): Ok(true)
    /// when it has (or none was made), Ok(false) while it is under way (its ARP, or the datagram
    /// still leaving), Err(SendTimeout) when it ended in a timeout (counted lost). `udp_send`
    /// returns before its datagram leaves, and [HIS] HIS 40 (`8de5214c`) allows no CLOSE before
    /// the end: a caller that is about to close checks this first ([`Self::udp_close`] refuses
    /// anyway).
    pub fn send_done(&mut self, n: u8) -> Result<bool, Error<S::Error>> {
        self.poll_send(n, 1)
    }

    /// Wait for the end of the SEND under way on socket `n`, at most `polls` status reads.
    fn poll_send(&mut self, n: u8, polls: u32) -> Result<bool, Error<S::Error>> {
        // A deferred datagram first: its SEND is issued here, so `pending` covers it. Without
        // this, a send behind a deferred one on the same socket saw no SEND under way, skipped
        // the wait, and issued its own SEND while the first's was still going (and a close
        // could follow a SEND at once, against HIS 40): emu's R1 hang on ba4165fa at 48 kS/s,
        // openg7250 13 Dec.
        self.complete()?;
        if !self.pending[n as usize] {
            return Ok(true);
        }
        for _ in 0..polls {
            let ir = self.read_u8(bsb::sock_reg(n), sock::IR)?;
            if ir & sock::IR_SENDOK != 0 {
                self.write(bsb::sock_reg(n), sock::IR, &[sock::IR_SENDOK])?;
                self.pending[n as usize] = false;
                return Ok(true);
            }
            if ir & sock::IR_TIMEOUT != 0 {
                self.write(bsb::sock_reg(n), sock::IR, &[sock::IR_TIMEOUT])?;
                self.pending[n as usize] = false;
                // [HIS] HIS 40 (`8de5214c`): a SEND ended by INT_TIMEOUT is a lost datagram.
                self.lost[n as usize] = self.lost[n as usize].saturating_add(1);
                self.timeouts[n as usize] = self.timeouts[n as usize].wrapping_add(1);
                return Err(Error::SendTimeout);
            }
        }
        Ok(false)
    }

    /// The previous send on socket `n` as a new send sees it ([`Self::finish_send`]): Ok(false)
    /// ended, Ok(true) ended by TIMEOUT (the new send goes and then reports it), `Busy` (counted
    /// in `dropped_busy`) while still under way, and any other error returned: an `Err(Spi)`
    /// there (a deferred datagram's TX_WR or SEND write failing in [`Self::complete`]) is no
    /// go-ahead (fw-m2's F1 on 223fd17d).
    fn previous_send(&mut self, n: u8) -> Result<bool, Error<S::Error>> {
        match self.finish_send(n) {
            Ok(true) => Ok(false),
            Ok(false) => {
                self.dropped_busy[n as usize] = self.dropped_busy[n as usize].saturating_add(1);
                Err(Error::Busy)
            }
            Err(Error::SendTimeout) => Ok(true),
            Err(e) => Err(e),
        }
    }

    /// Write socket `n`'s destination (Sn_DIPR, Sn_DPORT) and remember it; not known after a
    /// failed write.
    fn write_dest(&mut self, n: u8, ip: [u8; 4], port: u16) -> Result<(), Error<S::Error>> {
        self.dest[n as usize] = None;
        self.write(bsb::sock_reg(n), sock::DIPR, &ip)?;
        self.write(bsb::sock_reg(n), sock::DPORT, &port.to_be_bytes())?;
        self.dest[n as usize] = Some((ip, port));
        Ok(())
    }

    /// Send one datagram from socket `n`. Does not wait for the datagram to leave. The firmware
    /// issues one SEND at a time per socket (HIS 40's documented flow), so a send first waits for the end of the previous one on
    /// the same socket, at most `send_wait_polls` reads (about 1 ms); if it has not ended (an ARP
    /// under way) the datagram is dropped, counted in `dropped_busy`, and `Busy` returned: a
    /// slow destination never stalls the caller. A timeout of the previous datagram is reported
    /// by this call and the new one is still sent.
    pub fn udp_send(&mut self, n: u8, ip: [u8; 4], port: u16, data: &[u8]) -> Result<(), Error<S::Error>> {
        // The previous send on this socket must have ended: wait a little, else drop this one
        // (counted) rather than stall the caller on an ARP (0054).
        let timed_out = self.previous_send(n)?;
        let cap = self.buf_kib[n as usize] as usize * 1024;
        if data.len() > cap {
            return Err(Error::TooLarge);
        }
        // One read of Sn_TX_FSR and the destination only when it changes, as udp_send_deferred
        // (its reasoning below; fw-m4's per-datagram cut, here for the keyed status packet: emu's
        // proving rerun on 9e0edb2e, 145 us a packet, about seven chip accesses). The previous
        // SEND on this socket has ended (previous_send above, HIS 40's flow: one SEND at a time),
        // so the free size can only have risen since; a datagram larger than it is refused here
        // and nothing is written to the buffer.
        let free = self.read_u16(bsb::sock_reg(n), sock::TX_FSR)? as usize;
        if data.len() > free {
            return Err(Error::TooLarge);
        }
        if self.dest[n as usize] != Some((ip, port)) {
            self.write_dest(n, ip, port)?;
        }
        let wr = self.read_u16(bsb::sock_reg(n), sock::TX_WR)?;
        self.write(bsb::sock_tx(n), wr, data)?;
        self.write(bsb::sock_reg(n), sock::TX_WR, &wr.wrapping_add(data.len() as u16).to_be_bytes())?;
        self.issue_send(n)?;
        if timed_out { Err(Error::SendTimeout) } else { Ok(()) }
    }

    /// [`Ch394::udp_send`], but the datagram's data may still be going into the transmit buffer
    /// when this returns ([`DeferredWrite::start_write`]): TX_WR and SEND follow at the next
    /// access to the chip ([`Ch394::complete`]), so the caller works while the data goes out.
    /// Its checks, waits and drops are `udp_send`'s; a datagram counts in `sends` when its SEND
    /// is issued.
    pub fn udp_send_deferred(&mut self, n: u8, ip: [u8; 4], port: u16, data: &[u8]) -> Result<(), Error<S::Error>> {
        let timed_out = self.previous_send(n)?;
        let cap = self.buf_kib[n as usize] as usize * 1024;
        if data.len() > cap {
            return Err(Error::TooLarge);
        }
        // One read: the previous SEND on this socket has ended (finish_send above) and nothing
        // else sends on it, so Sn_TX_FSR does not move while it is read; the two reads of
        // read_u16_stable guard a counter that is moving (fw-m4's per-datagram cut). Even without
        // that premise it is safe: between our SENDs the free size only rises, and the burst reads
        // the MSB before the LSB, so a read torn by a rise gives the old MSB with a newer LSB,
        // which is never more than the free size at the end of the read (fw-m2's note).
        let free = self.read_u16(bsb::sock_reg(n), sock::TX_FSR)? as usize;
        if data.len() > free {
            return Err(Error::TooLarge);
        }
        // The destination only when it changed since this driver last wrote it.
        if self.dest[n as usize] != Some((ip, port)) {
            self.write_dest(n, ip, port)?;
        }
        let wr = self.read_u16(bsb::sock_reg(n), sock::TX_WR)?;
        let h = [(wr >> 8) as u8, wr as u8, Self::ctrl(bsb::sock_tx(n), true)];
        let going = self.spi.start_write(&h, data).map_err(Error::Spi)?;
        self.deferred = Some((n, wr.wrapping_add(data.len() as u16)));
        if !going {
            self.complete()?;
        }
        if timed_out { Err(Error::SendTimeout) } else { Ok(()) }
    }
}

impl<S: DeferredRead> Ch394<S> {
    /// [`Ch394::udp_recv`] up to the datagram's data, which is left coming in
    /// ([`DeferredRead::start_read`]): Sn_RX_RSR, the RECV flag cleared, RX_RD and the 8-byte
    /// header, then the read of the data (`max` bytes at most) started. The caller works while it
    /// comes in and ends it with [`RecvPending::finish`]; until then it holds the driver. None:
    /// the socket holds no datagram.
    pub fn udp_recv_start(&mut self, n: u8, max: usize) -> Result<Option<RecvPending<'_, S>>, Error<S::Error>> {
        let avail = self.read_u16_stable(bsb::sock_reg(n), sock::RX_RSR)? as usize;
        if avail < UDP_HDR {
            return Ok(None);
        }
        // As udp_recv_tail: INT_RECV cleared before the read.
        self.write(bsb::sock_reg(n), sock::IR, &[sock::IR_RECV])?;
        let rd = self.read_u16(bsb::sock_reg(n), sock::RX_RD)?;
        let mut h = [0u8; UDP_HDR];
        self.read(bsb::sock_rx(n), rd, &mut h)?;
        let len = u16::from_be_bytes([h[6], h[7]]) as usize;
        let take = len.min(max);
        let data_at = rd.wrapping_add(UDP_HDR as u16);
        // The header `read` would send for the data (no deferred send is open: `read` above
        // completed it).
        let head = [(data_at >> 8) as u8, data_at as u8, Self::ctrl(bsb::sock_rx(n), false)];
        if take > 0 {
            self.spi.start_read(&head, take).map_err(Error::Spi)?;
        }
        let d = Datagram { src_ip: [h[0], h[1], h[2], h[3]], src_port: u16::from_be_bytes([h[4], h[5]]), len: take, truncated: len - take };
        Ok(Some(RecvPending { chip: self, n, head, new_rd: data_at.wrapping_add(len as u16), d, done: false }))
    }
}
