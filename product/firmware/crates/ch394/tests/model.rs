// SPDX-License-Identifier: GPL-3.0-or-later
//! Host test of the CH394 driver against a small model of the W5500 register set.
use embedded_hal::spi::{ErrorKind, ErrorType, Operation, SpiDevice};
use g7250_ch394::*;

#[derive(Debug, PartialEq, Eq)]
struct E;
impl embedded_hal::spi::Error for E {
    fn kind(&self) -> ErrorKind {
        ErrorKind::Other
    }
}

/// Register model: common block, 8 socket register blocks, 8 RX and TX buffers of 2 KiB.
struct Chip {
    common: [u8; 0x40],
    sreg: [[u8; 0x30]; 8],
    rx: [[u8; 2048]; 8],
    tx: [[u8; 2048]; 8],
    sent: Vec<(u8, [u8; 4], u16, Vec<u8>)>,
    tx_rd: [u16; 8],
    /// RX read pointer at the last RECV, to compute what a RECV consumed.
    rx_base: [u16; 8],
    /// SEND does not end (an ARP under way): SEND_OK is not set.
    hold_sendok: bool,
    /// SEND ends with TIMEOUT (an ARP with no answer) instead of SEND_OK.
    timeout_send: bool,
    /// Per socket: writes starting at Sn_DIPR and at Sn_DPORT, and reads of Sn_TX_FSR.
    dipr_writes: [u32; 8],
    dport_writes: [u32; 8],
    fsr_reads: [u32; 8],
    /// The next write to an Sn_DPORT fails (a bus error), once.
    fail_dport_once: bool,
    /// Per socket: a SEND issued and not ended yet (no SEND_OK or TIMEOUT set by it), and the
    /// SENDs issued while one was. The firmware's rule is one SEND at a time per socket (the
    /// documented flow, HIS 40); what the chip does with a second is not known (gate 71 N1).
    under_way: [bool; 8],
    send_while_sending: [u32; 8],
    /// The chip never takes a command: Sn_CR keeps it.
    cr_stuck: bool,
    /// The chip holds each command for this many reads of Sn_CR, then takes it.
    cr_hold: u32,
    cr_hold_left: [u32; 8],
    /// Sn_RX_RSR rises by one after every read of it: two reads never agree.
    rsr_moving: bool,
    /// SPI transactions so far.
    transactions: u32,
    /// The next write to an Sn_TX_WR fails (a bus error), once.
    fail_txwr_once: bool,
    /// A held SEND (hold_sendok) ends with SEND_OK at this many reads of its Sn_IR; 0: never.
    end_after_ir_reads: u32,
    /// The next read of an Sn_CR fails (a bus error), once.
    fail_cr_read_once: bool,
    /// Every transaction: its header, then each operation (a write's bytes, a read's length).
    frames: Vec<Frame>,
}

/// One transaction's header, and its operations: (write, a write's bytes, the length).
type Frame = ([u8; 3], Vec<(bool, Vec<u8>, usize)>);

impl Chip {
    fn new() -> Self {
        let mut c = Chip { common: [0; 0x40], sreg: [[0; 0x30]; 8], rx: [[0; 2048]; 8], tx: [[0; 2048]; 8], sent: vec![], tx_rd: [0; 8], rx_base: [0; 8], hold_sendok: false, timeout_send: false, dipr_writes: [0; 8], dport_writes: [0; 8], fsr_reads: [0; 8], fail_dport_once: false, under_way: [false; 8], send_while_sending: [0; 8], cr_stuck: false, cr_hold: 0, cr_hold_left: [0; 8], rsr_moving: false, transactions: 0, fail_txwr_once: false, end_after_ir_reads: 0, fail_cr_read_once: false, frames: vec![] };
        c.common[0x39] = 0x04;
        c.common[0x09..0x0F].copy_from_slice(&[0x02, 0xAB, 0xCD, 0x00, 0x00, 0x01]);
        c.common[0x2E] = 0b011; // link up, 100 Mbit/s, half duplex
        for s in &mut c.sreg {
            s[0x20] = 0x08; // TX_FSR = 2048
        }
        c
    }

    /// The network delivers a datagram to socket n.
    fn deliver(&mut self, n: usize, ip: [u8; 4], port: u16, data: &[u8]) {
        let rsr = u16::from_be_bytes([self.sreg[n][0x26], self.sreg[n][0x27]]);
        let rd = u16::from_be_bytes([self.sreg[n][0x28], self.sreg[n][0x29]]);
        let mut at = rd.wrapping_add(rsr);
        let mut put = |b: u8, at: &mut u16| {
            self.rx[n][(*at as usize) % 2048] = b;
            *at = at.wrapping_add(1);
        };
        for b in ip.iter().copied().chain(port.to_be_bytes()).chain((data.len() as u16).to_be_bytes()).chain(data.iter().copied()) {
            put(b, &mut at);
        }
        let rsr = rsr + 8 + data.len() as u16;
        self.sreg[n][0x26..0x28].copy_from_slice(&rsr.to_be_bytes());
    }

    fn command(&mut self, n: usize, cmd: u8) {
        match cmd {
            0x01 => self.sreg[n][0x03] = if self.sreg[n][0] == 0x02 { 0x22 } else { 0x13 },
            0x10 => self.sreg[n][0x03] = 0x00,
            0x40 => {
                // RECV: the consumed bytes leave RX_RSR.
                let rd = u16::from_be_bytes([self.sreg[n][0x28], self.sreg[n][0x29]]);
                let rsr = u16::from_be_bytes([self.sreg[n][0x26], self.sreg[n][0x27]]);
                let used = rd.wrapping_sub(self.rx_base[n]);
                self.sreg[n][0x26..0x28].copy_from_slice(&(rsr - used).to_be_bytes());
                self.rx_base[n] = rd;
            }
            0x20 => {
                let wr = u16::from_be_bytes([self.sreg[n][0x24], self.sreg[n][0x25]]);
                let mut d = vec![];
                let mut a = self.tx_rd[n];
                while a != wr {
                    d.push(self.tx[n][(a as usize) % 2048]);
                    a = a.wrapping_add(1);
                }
                self.tx_rd[n] = wr;
                let ip = [self.sreg[n][0x0C], self.sreg[n][0x0D], self.sreg[n][0x0E], self.sreg[n][0x0F]];
                let port = u16::from_be_bytes([self.sreg[n][0x10], self.sreg[n][0x11]]);
                self.sent.push((n as u8, ip, port, d));
                if self.under_way[n] {
                    self.send_while_sending[n] += 1;
                }
                self.under_way[n] = self.hold_sendok && !self.timeout_send;
                if self.timeout_send {
                    self.sreg[n][0x02] |= 0x08;
                } else if !self.hold_sendok {
                    self.sreg[n][0x02] |= 0x10;
                }
            }
            _ => {}
        }
        self.cr_hold_left[n] = self.cr_hold;
        self.sreg[n][0x01] = if self.cr_stuck || self.cr_hold > 0 { cmd } else { 0 };
    }
}

struct Dev(Chip);

impl ErrorType for Dev {
    type Error = E;
}

impl SpiDevice for Dev {
    fn transaction(&mut self, ops: &mut [Operation<'_, u8>]) -> Result<(), E> {
        let (h, rest) = ops.split_first_mut().unwrap();
        let h = match h {
            Operation::Write(h) => [h[0], h[1], h[2]],
            _ => panic!("frame must start with the 3-byte header"),
        };
        let addr = u16::from_be_bytes([h[0], h[1]]);
        let block = h[2] >> 3;
        let write = h[2] & 0x04 != 0;
        assert_eq!(h[2] & 0x03, 0, "variable data length mode");
        let c = &mut self.0;
        c.transactions += 1;
        let ops: Frame = (h, rest
            .iter()
            .map(|op| match op {
                Operation::Write(d) => (true, d.to_vec(), d.len()),
                Operation::Read(b) => (false, vec![], b.len()),
                _ => (false, vec![], usize::MAX),
            })
            .collect());
        c.frames.push(ops);
        if block % 4 == 1 {
            let n = (block / 4) as usize;
            match (write, addr) {
                (true, 0x0C) => c.dipr_writes[n] += 1,
                (true, 0x10) => {
                    c.dport_writes[n] += 1;
                    if core::mem::take(&mut c.fail_dport_once) {
                        return Err(E);
                    }
                }
                (false, 0x20) => c.fsr_reads[n] += 1,
                (false, 0x01) => {
                    if core::mem::take(&mut c.fail_cr_read_once) {
                        return Err(E);
                    }
                }
                (true, 0x24) => {
                    if core::mem::take(&mut c.fail_txwr_once) {
                        return Err(E);
                    }
                }
                (false, 0x02) if c.under_way[n] && c.end_after_ir_reads > 0 => {
                    c.end_after_ir_reads -= 1;
                    if c.end_after_ir_reads == 0 {
                        c.sreg[n][0x02] |= 0x10;
                        c.under_way[n] = false;
                    }
                }
                _ => {}
            }
        }
        for op in rest {
            match op {
                Operation::Read(buf) => {
                    assert!(!write);
                    for (i, b) in buf.iter_mut().enumerate() {
                        let a = addr.wrapping_add(i as u16) as usize;
                        *b = match block {
                            0 => c.common[a],
                            x if x % 4 == 1 => c.sreg[(x / 4) as usize][a],
                            x if x % 4 == 2 => c.tx[(x / 4) as usize][a % 2048],
                            x => c.rx[(x / 4) as usize][a % 2048],
                        };
                    }
                }
                Operation::Write(data) => {
                    assert!(write);
                    for (i, &b) in data.iter().enumerate() {
                        let a = addr.wrapping_add(i as u16) as usize;
                        match block {
                            0 if a == 0x15 => {
                                // IR: write 1 to clear. A model choice, to catch the order: once
                                // UNREACH is cleared the address and port read 0 here.
                                if b & c.common[a] & 0x40 != 0 {
                                    c.common[0x28..0x2E].fill(0);
                                }
                                c.common[a] &= !b;
                            }
                            0 => c.common[a] = b,
                            x if x % 4 == 1 => {
                                let n = (x / 4) as usize;
                                match a {
                                    0x01 => c.command(n, b),
                                    0x02 => c.sreg[n][a] &= !b,
                                    _ => c.sreg[n][a] = b,
                                }
                            }
                            x if x % 4 == 2 => c.tx[(x / 4) as usize][a % 2048] = b,
                            _ => panic!("RX buffer is read-only"),
                        }
                    }
                }
                _ => panic!("unexpected operation"),
            }
        }
        if !write && block % 4 == 1 && addr == 0x01 {
            let n = (block / 4) as usize;
            if c.cr_hold_left[n] > 0 {
                c.cr_hold_left[n] -= 1;
                if c.cr_hold_left[n] == 0 && !c.cr_stuck {
                    c.sreg[n][0x01] = 0;
                }
            }
        }
        if c.rsr_moving && !write && block % 4 == 1 && addr == 0x26 {
            let n = (block / 4) as usize;
            let rsr = u16::from_be_bytes([c.sreg[n][0x26], c.sreg[n][0x27]]).wrapping_add(1);
            c.sreg[n][0x26..0x28].copy_from_slice(&rsr.to_be_bytes());
        }
        Ok(())
    }
}

impl DeferredWrite for Dev {}
impl DeferredRead for Dev {}

/// A device that leaves every write's data going out until `finish_write`, as the board's BDMA
/// path does, and refuses any transaction meanwhile (the driver must complete the write first).
struct Lazy {
    dev: Dev,
    open: Option<(Vec<u8>, Vec<u8>)>,
    started: usize,
    /// The data's transfer fails: nothing of it reaches the chip.
    fail: bool,
}

impl ErrorType for Lazy {
    type Error = E;
}

impl SpiDevice for Lazy {
    fn transaction(&mut self, ops: &mut [Operation<'_, u8>]) -> Result<(), E> {
        assert!(self.open.is_none(), "a transaction while a write's data is still going out");
        self.dev.transaction(ops)
    }
}

impl DeferredWrite for Lazy {
    fn start_write(&mut self, head: &[u8], data: &[u8]) -> Result<bool, E> {
        assert!(self.open.is_none(), "a write started while another is going out");
        self.open = Some((head.to_vec(), data.to_vec()));
        self.started += 1;
        Ok(true)
    }
    fn finish_write(&mut self) -> Result<(), E> {
        if let Some((h, d)) = self.open.take() {
            if self.fail {
                return Err(E);
            }
            self.dev.transaction(&mut [Operation::Write(&h), Operation::Write(&d)])?;
        }
        Ok(())
    }
}

fn lazy() -> Ch394<Lazy> {
    Ch394::new(Lazy { dev: Dev(Chip::new()), open: None, started: 0, fail: false })
}

#[test]
fn a_deferred_send_whose_transfer_fails_is_lost_and_counted_and_the_next_access_goes_ahead() {
    // fw-m2's E1, E2 and T1 on 7055069e: the datagram is not sent (no TX_WR, no SEND), it counts
    // in lost and failed_deferred, and the access that completes it goes ahead (Ok), not failed
    // by the earlier transfer.
    let mut c = Ch394::new(Lazy { dev: Dev(Chip::new()), open: None, started: 0, fail: true });
    c.udp_send_deferred(5, [192, 168, 1, 5], 1035, &[8; 100]).unwrap();
    assert_eq!(c.probe().unwrap(), 0x04, "the next access goes ahead");
    assert_eq!((c.lost[5], c.failed_deferred[5], c.sends[5]), (1, 1, 0));
    let mut l = c.release();
    assert!(l.dev.0.sent.is_empty(), "nothing sent");
    assert_eq!(&l.dev.0.sreg[5][0x24..0x26], &[0, 0], "TX_WR not moved");
    // The device works again: the next datagram goes out whole.
    l.fail = false;
    l.open = None;
    let mut c = Ch394::new(l);
    c.udp_send_deferred(5, [192, 168, 1, 5], 1035, &[9; 100]).unwrap();
    c.complete().unwrap();
    assert_eq!(c.sends[5], 1);
    assert_eq!(c.release().dev.0.sent, vec![(5, [192, 168, 1, 5], 1035, vec![9; 100])]);
}

#[test]
fn a_deferred_send_issues_its_send_only_after_its_data_and_at_the_next_access_fw_m4_item_a() {
    // Ch394::udp_send_deferred (the DDC0 path at 192 kS/s): the data goes out by DMA while the
    // caller packs the next packet; TX_WR and SEND follow at the next access to the chip, in
    // udp_send's order, and no register is touched while the data is still going in.
    let mut c = lazy();
    c.udp_send_deferred(5, [192, 168, 1, 5], 1035, &[7; 100]).unwrap();
    assert_eq!(c.sends[5], 0, "no SEND yet: the data is still going out");
    let l = c.release();
    assert!(l.open.is_some(), "the data's write left open");
    assert!(l.dev.0.sent.is_empty(), "nothing sent before the data is in");
    // The next access completes it: data, TX_WR, SEND.
    let mut c = lazy();
    c.udp_send_deferred(5, [192, 168, 1, 5], 1035, &[7; 100]).unwrap();
    assert_eq!(c.probe().unwrap(), 0x04, "any access first completes the send");
    assert_eq!(c.sends[5], 1);
    let l = c.release();
    assert!(l.open.is_none());
    assert_eq!(l.dev.0.sent, vec![(5, [192, 168, 1, 5], 1035, vec![7; 100])]);
    // Back to back, as packets of one pass: each in order, whole, the second's wait for the
    // first's SEND_OK after its completion.
    let mut c = lazy();
    for k in 0..3u8 {
        c.udp_send_deferred(5, [10, 0, 0, 1], 1035, &[k; 1444]).unwrap();
    }
    c.complete().unwrap();
    assert_eq!(c.sends[5], 3);
    let l = c.release();
    assert_eq!(l.started, 3);
    assert_eq!(l.dev.0.sent.iter().map(|x| (x.0, x.3.len(), x.3[0])).collect::<Vec<_>>(), vec![(5, 1444, 0), (5, 1444, 1), (5, 1444, 2)]);
}

#[test]
fn a_send_behind_a_deferred_one_waits_for_its_send_to_end_and_is_dropped_if_it_has_not() {
    // emu's R1 hang on ba4165fa (openg7250 13 Dec): the send after a deferred one on the same
    // socket asked whether a SEND was under way before the deferred one's SEND was issued, so it
    // never waited, and its own SEND went to the chip while the first's was still going.
    // The chip does not end a SEND (an ARP under way).
    // The chip does not end a SEND within one send's wait (an ARP under way): it ends the
    // first at its 150th status read, past the second send's 100.
    let held = |end_after_ir_reads| {
        let mut chip = Chip::new();
        chip.hold_sendok = true;
        chip.end_after_ir_reads = end_after_ir_reads;
        Ch394::new(Lazy { dev: Dev(chip), open: None, started: 0, fail: false })
    };
    let mut c = held(150);
    c.udp_send_deferred(5, [10, 0, 0, 1], 1035, &[1; 1444]).unwrap();
    // The first's data still going out: the second completes it (SEND issued, not ended),
    // waits for it, and is dropped, counted, not sent.
    assert!(matches!(c.udp_send_deferred(5, [10, 0, 0, 1], 1035, &[2; 1444]), Err(Error::Busy)));
    assert_eq!((c.sends[5], c.dropped_busy[5]), (1, 1));
    // The same driver: the third waits on, sees the first's SEND_OK, and goes out (fw-m2's T1).
    c.udp_send_deferred(5, [10, 0, 0, 1], 1035, &[4; 1444]).unwrap();
    c.complete().unwrap();
    assert_eq!((c.sends[5], c.dropped_busy[5]), (2, 1));
    let l = c.release();
    assert_eq!(l.dev.0.send_while_sending[5], 0, "no SEND met another under way");
    // No close straight after a SEND either (HIS 40): the deferred one counts as under way.
    let mut c2 = held(0);
    c2.udp_send_deferred(5, [10, 0, 0, 1], 1035, &[3; 10]).unwrap();
    assert_eq!(c2.udp_close(5), Err(Error::SendUnderWay), "the deferred SEND is under way");
    assert!(!c2.send_done(5).unwrap());
    assert_eq!(c2.release().dev.0.send_while_sending[5], 0);
    assert_eq!(l.dev.0.sent.iter().map(|s| s.3[0]).collect::<Vec<_>>(), vec![1, 4]);
}

#[test]
fn a_deferred_datagram_whose_tx_wr_write_fails_is_lost_counted_and_the_send_behind_it_fails() {
    // fw-m2's F1 on 223fd17d: the TX_WR or SEND write of a deferred datagram fails in complete()
    // (here behind the next send's status check): the datagram is not sent, counts in lost and
    // failed_deferred (the DDC0 path counts it as its own), and the next send returns the error
    // instead of going ahead as if all were well.
    let mut chip = Chip::new();
    chip.fail_txwr_once = true;
    let mut c = Ch394::new(Lazy { dev: Dev(chip), open: None, started: 0, fail: false });
    c.udp_send_deferred(5, [10, 0, 0, 1], 1035, &[1; 100]).unwrap();
    assert!(matches!(c.udp_send_deferred(5, [10, 0, 0, 1], 1035, &[2; 100]), Err(Error::Spi(_))));
    assert_eq!((c.lost[5], c.failed_deferred[5], c.sends[5], c.dropped_busy[5]), (1, 1, 0, 0));
    // The plain send too returns it, and nothing is under way after it: the next one goes.
    let mut chip = Chip::new();
    chip.fail_txwr_once = true;
    let mut c2 = Ch394::new(Lazy { dev: Dev(chip), open: None, started: 0, fail: false });
    c2.udp_send_deferred(5, [10, 0, 0, 1], 1035, &[1; 100]).unwrap();
    assert!(matches!(c2.udp_send(5, [10, 0, 0, 1], 1035, &[2; 100]), Err(Error::Spi(_))));
    assert_eq!((c2.lost[5], c2.failed_deferred[5], c2.sends[5]), (1, 1, 0));
    // The device works again: the next datagram goes out whole, the lost one never.
    c.udp_send_deferred(5, [10, 0, 0, 1], 1035, &[3; 100]).unwrap();
    c.complete().unwrap();
    assert_eq!(c.sends[5], 1);
    assert_eq!(c.release().dev.0.sent, vec![(5, [10, 0, 0, 1], 1035, vec![3; 100])]);
}

#[test]
fn a_deferred_send_writes_the_destination_only_when_it_changes_and_reads_tx_fsr_once() {
    // fw-m4's per-datagram cut (openg7250, 12 Dec): Sn_DIPR and Sn_DPORT only on a destination
    // change, Sn_TX_FSR read once per datagram; every datagram still goes to its destination.
    let (a, b) = (([192, 168, 1, 5], 1035u16), ([192, 168, 1, 6], 1035u16));
    let mut c = chip();
    c.udp_send_deferred(5, a.0, a.1, &[1; 10]).unwrap();
    c.udp_send_deferred(5, a.0, a.1, &[2; 10]).unwrap();
    c.udp_send_deferred(5, a.0, a.1, &[3; 10]).unwrap();
    // A new owner: both rewritten; the port alone changing rewrites both too.
    c.udp_send_deferred(5, b.0, b.1, &[4; 10]).unwrap();
    c.udp_send_deferred(5, b.0, 50_000, &[5; 10]).unwrap();
    // A socket open forgets what the socket holds: the next send writes both again.
    c.udp_open(5, 1035).unwrap();
    c.udp_send_deferred(5, b.0, 50_000, &[6; 10]).unwrap();
    // So does a close.
    c.udp_close(5).unwrap();
    c.udp_send_deferred(5, b.0, 50_000, &[7; 10]).unwrap();
    // A plain udp_send writes them on a change too and keeps the cache in step: none after it to
    // the same, and none for a second udp_send to the same.
    c.udp_send(5, a.0, a.1, &[8; 10]).unwrap();
    c.udp_send_deferred(5, a.0, a.1, &[9; 10]).unwrap();
    c.udp_send(5, a.0, a.1, &[10; 10]).unwrap();
    let d = c.release().0;
    assert_eq!(d.dipr_writes[5], 6, "a, b, port change, after open, after close, udp_send's change");
    assert_eq!(d.dport_writes[5], 6);
    assert_eq!(d.fsr_reads[5], 10, "one per datagram, udp_send's included");
    let to: Vec<([u8; 4], u16, u8)> = d.sent.iter().map(|x| (x.1, x.2, x.3[0])).collect();
    assert_eq!(
        to,
        vec![(a.0, a.1, 1), (a.0, a.1, 2), (a.0, a.1, 3), (b.0, b.1, 4), (b.0, 50_000, 5), (b.0, 50_000, 6), (b.0, 50_000, 7), (a.0, a.1, 8), (a.0, a.1, 9), (a.0, a.1, 10)],
        "every datagram to its destination"
    );
}

#[test]
fn a_failed_destination_write_leaves_it_unknown_so_the_next_send_writes_both() {
    // fw-m2's test on ba4165fa: Sn_DIPR written, Sn_DPORT failed; the cache must not hold the
    // destination, so the next datagram to it writes both again and reaches it.
    let mut d = Chip::new();
    d.fail_dport_once = true;
    let mut c = Ch394::new(Dev(d));
    assert!(matches!(c.udp_send_deferred(5, [10, 0, 0, 1], 1035, &[1]), Err(Error::Spi(_))));
    c.udp_send_deferred(5, [10, 0, 0, 1], 1035, &[2]).unwrap();
    let d = c.release().0;
    assert_eq!((d.dipr_writes[5], d.dport_writes[5]), (2, 2), "both written again after the failure");
    assert_eq!(d.sent, vec![(5, [10, 0, 0, 1], 1035, vec![2])], "the second datagram, to its destination");
}

#[test]
fn a_soft_reset_forgets_every_socket_s_destination() {
    let mut c = chip();
    c.udp_send_deferred(5, [10, 0, 0, 1], 1035, &[1]).unwrap();
    c.udp_send_deferred(5, [10, 0, 0, 1], 1035, &[2]).unwrap();
    c.soft_reset().unwrap();
    c.udp_send_deferred(5, [10, 0, 0, 1], 1035, &[3]).unwrap();
    let d = c.release().0;
    assert_eq!((d.dipr_writes[5], d.dport_writes[5]), (2, 2), "written again after the reset");
}

#[test]
fn a_deferred_send_on_a_device_that_writes_at_once_is_a_plain_send() {
    // The trait's defaults (a device without DMA): udp_send_deferred sends at once.
    let mut c = chip();
    c.udp_send_deferred(3, [10, 0, 0, 2], 4000, &[1, 2, 3]).unwrap();
    assert_eq!(c.sends[3], 1);
    assert_eq!(c.release().0.sent, vec![(3, [10, 0, 0, 2], 4000, vec![1, 2, 3])]);
}

fn chip() -> Ch394<Dev> {
    Ch394::new(Dev(Chip::new()))
}

#[test]
fn probe_mac_link() {
    let mut c = chip();
    assert_eq!(c.probe().unwrap(), 0x04);
    assert_eq!(c.mac().unwrap(), [0x02, 0xAB, 0xCD, 0x00, 0x00, 0x01]);
    let l = c.link().unwrap();
    assert!(l.up && l.mbit_100 && !l.full_duplex);
    assert_eq!(l.speed(), 100);
}

#[test]
fn no_chip_is_reported() {
    let mut d = Chip::new();
    d.common[0x39] = 0xFF;
    let mut c = Ch394::new(Dev(d));
    assert!(matches!(c.probe(), Err(Error::NoChip(0xFF))));
}

#[test]
fn set_ip_writes_registers() {
    let mut c = chip();
    c.set_ip([192, 168, 1, 20], [255, 255, 255, 0], [192, 168, 1, 1]).unwrap();
    let d = c.release().0;
    assert_eq!(&d.common[0x01..0x05], &[192, 168, 1, 1]);
    assert_eq!(&d.common[0x05..0x09], &[255, 255, 255, 0]);
    assert_eq!(&d.common[0x0F..0x13], &[192, 168, 1, 20]);
}

#[test]
fn udp_open_recv_send() {
    let mut c = chip();
    c.udp_open(0, 1024).unwrap();
    let mut buf = [0u8; 64];
    assert_eq!(c.udp_recv(0, &mut buf).unwrap(), None);
    let mut d = c.release().0;
    assert_eq!(d.sreg[0][0x03], 0x22);
    assert_eq!(&d.sreg[0][0x04..0x06], &1024u16.to_be_bytes());
    let mut req = [0u8; 60];
    req[4] = 2;
    d.deliver(0, [192, 168, 1, 5], 50123, &req);
    d.deliver(0, [192, 168, 1, 6], 50124, &[9, 9, 9]);
    let mut c = Ch394::new(Dev(d));
    let g = c.udp_recv(0, &mut buf).unwrap().unwrap();
    assert_eq!((g.src_ip, g.src_port, g.len, g.truncated), ([192, 168, 1, 5], 50123, 60, 0));
    assert_eq!(buf[4], 2);
    // A datagram larger than the buffer is truncated and fully consumed.
    let mut small = [0u8; 2];
    let g = c.udp_recv(0, &mut small).unwrap().unwrap();
    assert_eq!((g.src_port, g.len, g.truncated), (50124, 2, 1));
    assert_eq!(c.udp_recv(0, &mut buf).unwrap(), None);
    // A head and one byte further on (a High Priority packet's byte 1443; 0101): only those
    // are read, the datagram fully consumed; a tail past the datagram's end is not read.
    let mut d = c.release().0;
    let mut long = [0u8; 40];
    for (i, b) in long.iter_mut().enumerate() {
        *b = i as u8;
    }
    d.deliver(0, [192, 168, 1, 7], 50125, &long);
    d.deliver(0, [192, 168, 1, 7], 50126, &long[..10]);
    let mut c = Ch394::new(Dev(d));
    let (mut head, mut tail) = ([0u8; 4], [0u8; 1]);
    let (g, got) = c.udp_recv_tail(0, &mut head, 39, &mut tail).unwrap().unwrap();
    assert_eq!((g.src_port, g.len, g.truncated, got, head, tail), (50125, 4, 36, true, [0, 1, 2, 3], [39]));
    let (g, got) = c.udp_recv_tail(0, &mut head, 39, &mut tail).unwrap().unwrap();
    assert_eq!((g.src_port, g.len, g.truncated, got), (50126, 4, 6, false));
    assert_eq!(c.udp_recv(0, &mut buf).unwrap(), None);
    c.udp_send(0, [192, 168, 1, 5], 50123, &[1, 2, 3, 4]).unwrap();
    let d = c.release().0;
    assert_eq!(d.sent, vec![(0, [192, 168, 1, 5], 50123, vec![1, 2, 3, 4])]);
}

#[test]
fn buffers_are_checked() {
    let mut c = chip();
    // More than 16 KiB in a direction, or a socket above 16: refused ([CH394] 7.2.12-13).
    assert!(matches!(c.set_buffers([4, 4, 4, 4, 1, 0, 0, 0], [2; 8]), Err(Error::TooLarge)));
    assert!(matches!(c.set_buffers([2; 8], [17, 0, 0, 0, 0, 0, 0, 0]), Err(Error::TooLarge)));
    // Any size 0-16 is allowed, powers of two or not (3 KiB, 6 KiB).
    c.set_buffers([1, 2, 1, 3, 6, 0, 2, 1], [1, 1, 1, 0, 0, 8, 2, 3]).unwrap();
    // A datagram larger than its socket's transmit buffer is refused.
    assert!(matches!(c.udp_send(0, [1, 2, 3, 4], 1, &[0u8; 1500]), Err(Error::TooLarge)));
}

#[test]
fn send_done_tells_a_send_under_way_from_one_that_ended_his_40() {
    // [HIS] HIS 40 (8de5214c): no CLOSE before a SEND has ended. send_done reports a send still
    // under way (SEND_OK not set yet, an ARP), from one read, and its end.
    let mut c = chip();
    assert!(c.send_done(7).unwrap(), "no send made: done");
    c.udp_open(7, 7251).unwrap();
    let mut d = c.release().0;
    d.hold_sendok = true;
    let mut c = Ch394::new(Dev(d));
    c.udp_send(7, [10, 0, 0, 1], 5000, &[1]).unwrap();
    assert!(!c.send_done(7).unwrap(), "SEND_OK not set: under way");
    assert!(!c.send_done(7).unwrap(), "still under way: no wait, no change");
    // A send the chip ends at once: done from the status read, and SEND_OK cleared by it.
    let mut d = c.release().0;
    d.hold_sendok = false;
    let mut c = Ch394::new(Dev(d));
    c.udp_send(7, [10, 0, 0, 1], 5000, &[2]).unwrap();
    let d = c.release().0;
    assert_eq!(d.sreg[7][0x02] & 0x10, 0x10, "the model sets SEND_OK at once");
    let mut c = Ch394::new(Dev(d));
    c.udp_send(7, [10, 0, 0, 1], 5000, &[3]).unwrap();
    assert!(c.send_done(7).unwrap(), "SEND_OK set: done");
    assert!(c.send_done(7).unwrap(), "and stays done");
    let d = c.release().0;
    assert_eq!(d.sreg[7][0x02] & 0x10, 0, "SEND_OK cleared");
    let sent: Vec<u8> = d.sent.iter().filter(|s| s.0 == 7).map(|s| s.3[0]).collect();
    assert_eq!(sent, vec![1, 2, 3]);
}

#[test]
fn no_close_or_reopen_before_a_send_ends_a_timeout_is_lost_and_a_reset_counts_the_rest_his_40() {
    // [HIS] HIS 40 (8de5214c): no CLOSE or re-open after a SEND until SEND_OK or TIMEOUT; a SEND
    // ended by TIMEOUT is a lost datagram; the software reset (MODE bit 7) instead of a CLOSE
    // for a chip that ends neither, the datagram counted lost.
    let mut c = chip();
    c.udp_open(7, 7251).unwrap();
    let mut d = c.release().0;
    d.hold_sendok = true;
    let mut c = Ch394::new(Dev(d));
    c.udp_send(7, [10, 0, 0, 1], 5000, &[1]).unwrap();
    assert_eq!(c.sends, [0, 0, 0, 0, 0, 0, 0, 1], "one SEND counted, on its socket (fw-m2's B2)");
    assert_eq!(c.udp_close(7), Err(Error::SendUnderWay), "no CLOSE while the SEND is under way");
    assert_eq!(c.udp_open(7, 68), Err(Error::SendUnderWay), "nor a re-open, which closes first");
    let d = c.release().0;
    assert_eq!(d.sreg[7][0x03], 0x22, "the socket is still open in UDP");
    assert_eq!(d.sreg[7][0x00], 0x02, "on its old mode");
    // The chip never ends it: the software reset instead, the datagram counted lost.
    let mut c = Ch394::new(Dev(d));
    c.udp_send(7, [10, 0, 0, 1], 5000, &[2]).ok();
    // (A fresh driver knows of the send it made itself only.)
    assert_eq!(c.udp_close(7), Err(Error::SendUnderWay));
    assert_eq!(c.soft_reset(), Ok(1));
    assert_eq!(c.lost[7], 1);
    assert_eq!(c.udp_close(7), Ok(()), "nothing under way after the reset");
    let d = c.release().0;
    assert_eq!(d.common[0x00] & 0x80, 0x80, "MODE bit 7 written");
    // A SEND ended by TIMEOUT: closed at once, the datagram counted lost.
    let mut d = d;
    d.common[0x00] = 0;
    d.hold_sendok = false;
    d.timeout_send = true;
    let mut c = Ch394::new(Dev(d));
    c.udp_open(7, 7251).unwrap();
    c.udp_send(7, [10, 0, 0, 1], 5000, &[3]).unwrap();
    assert_eq!(c.udp_close(7), Ok(()));
    assert_eq!(c.lost[7], 1, "the TIMEOUT is a lost datagram");
    let d = c.release().0;
    assert_eq!(d.sreg[7][0x03], 0x00, "closed");
    // A SEND that ended with SEND_OK: closed, nothing lost.
    let mut d = d;
    d.timeout_send = false;
    let mut c = Ch394::new(Dev(d));
    c.udp_open(7, 7251).unwrap();
    c.udp_send(7, [10, 0, 0, 1], 5000, &[4]).unwrap();
    assert_eq!(c.udp_close(7), Ok(()));
    assert_eq!(c.lost[7], 0);
    // A send refused (Busy) is no SEND and not counted.
    let mut d = c.release().0;
    d.hold_sendok = true;
    let mut c = Ch394::new(Dev(d));
    c.udp_open(7, 7251).unwrap();
    c.udp_send(7, [10, 0, 0, 1], 5000, &[5]).unwrap();
    assert_eq!(c.udp_send(7, [10, 0, 0, 1], 5000, &[6]), Err(Error::Busy));
    assert_eq!(c.sends[7], 1);
}

#[test]
fn a_send_whose_command_register_does_not_clear_is_under_way_not_lost_fw_m2_h1() {
    // fw-m2's H1 on b8425c86: a SEND whose Sn_CR stays set past poll_limit (an ARP may hold it)
    // is under way: no SEND or CLOSE follows it on the socket, and it ends by SEND_OK, TIMEOUT
    // or the soft reset, which counts it lost.
    let mut chip = Chip::new();
    chip.hold_sendok = true;
    chip.cr_stuck = true;
    let mut c = Ch394::new(Dev(chip));
    c.poll_limit = 200;
    c.udp_send(2, [10, 0, 0, 1], 4000, &[1]).unwrap();
    assert_eq!((c.sends[2], c.lost[2]), (1, 0));
    assert_eq!(c.udp_close(2), Err(Error::SendUnderWay));
    assert!(matches!(c.udp_send(2, [10, 0, 0, 1], 4000, &[2]), Err(Error::Busy)));
    assert_eq!(c.release().0.send_while_sending[2], 0);
    // A deferred datagram's SEND the same way, and the soft reset counts it lost.
    let mut chip = Chip::new();
    chip.hold_sendok = true;
    chip.cr_stuck = true;
    let mut c = Ch394::new(Lazy { dev: Dev(chip), open: None, started: 0, fail: false });
    c.poll_limit = 200;
    c.udp_send_deferred(5, [10, 0, 0, 1], 1035, &[3; 100]).unwrap();
    c.complete().unwrap();
    assert_eq!((c.sends[5], c.lost[5], c.failed_deferred[5]), (1, 0, 0));
    assert_eq!(c.udp_close(5), Err(Error::SendUnderWay));
    assert!(!c.send_done(5).unwrap());
    assert_eq!(c.soft_reset(), Ok(1));
    assert_eq!(c.lost[5], 1);
    assert_eq!(c.release().dev.0.send_while_sending[5], 0);
    // fw-m2's N1 on f56be006: a failed read of Sn_CR after a good SEND write is under way too.
    let mut chip = Chip::new();
    chip.hold_sendok = true;
    chip.fail_cr_read_once = true;
    let mut c = Ch394::new(Dev(chip));
    c.udp_send(3, [10, 0, 0, 1], 4000, &[1]).unwrap();
    assert!(c.send_pending(3));
    assert_eq!((c.sends[3], c.lost[3]), (1, 0));
    assert_eq!(c.udp_close(3), Err(Error::SendUnderWay));
}

#[test]
fn a_timeout_counts_in_timeouts_and_accepted_lost_whoever_reads_it_fw_m2_t1() {
    // fw-m2's T1 on a9384502: the net loop's send watch (send_done) may read the TIMEOUT before
    // the next send does; the loss counts the same way either way.
    let mut chip = Chip::new();
    chip.timeout_send = true;
    let mut c = Ch394::new(Lazy { dev: Dev(chip), open: None, started: 0, fail: false });
    c.udp_send_deferred(5, [10, 0, 0, 1], 1035, &[1; 100]).unwrap();
    // The watch reads first: the TIMEOUT is consumed there.
    assert_eq!(c.send_done(5), Err(Error::SendTimeout));
    assert_eq!((c.timeouts[5], c.lost[5], c.accepted_lost(5)), (1, 1, 1));
    // The next send no longer sees it: Ok, and nothing is counted twice.
    c.udp_send_deferred(5, [10, 0, 0, 1], 1035, &[2; 100]).unwrap();
    assert_eq!(c.accepted_lost(5), 1);
    // The send behind reads it: Err(SendTimeout) for an earlier datagram, its own sent.
    assert_eq!(c.udp_send_deferred(5, [10, 0, 0, 1], 1035, &[3; 100]), Err(Error::SendTimeout));
    assert_eq!((c.timeouts[5], c.accepted_lost(5)), (2, 2));
    c.complete().unwrap();
    assert_eq!(c.sends[5], 3, "every datagram's SEND issued");
    // A failed transfer adds to the same count.
    let mut c = Ch394::new(Lazy { dev: Dev(Chip::new()), open: None, started: 0, fail: true });
    c.udp_send_deferred(5, [10, 0, 0, 1], 1035, &[4; 100]).unwrap();
    c.complete().unwrap();
    assert_eq!((c.failed_deferred[5], c.timeouts[5], c.accepted_lost(5)), (1, 0, 1));
}

#[test]
fn a_flood_on_a_socket_is_a_short_pause_and_a_bus_failure_a_long_one_fw_m2_h2() {
    // fw-m2's H2 on b8425c86: a counter kept moving (short frames arriving) ends the read in
    // Stuck, which pauses the net loop 1 ms, inside the DRDY ring; a bus failure pauses 100 ms.
    let mut chip = Chip::new();
    chip.rsr_moving = true;
    let mut c = Ch394::new(Dev(chip));
    c.poll_limit = 200;
    let e = c.udp_recv(0, &mut [0u8; 64]).unwrap_err();
    assert_eq!(e, Error::Stuck);
    assert_eq!(e.recv_pause_ms(), g7250_ch394::RECV_STUCK_PAUSE_MS);
    assert_eq!(g7250_ch394::RECV_STUCK_PAUSE_MS, 1);
    assert_eq!(Error::Spi(E).recv_pause_ms(), g7250_ch394::RECV_FAULT_PAUSE_MS);
    assert_eq!(g7250_ch394::RECV_FAULT_PAUSE_MS, 100);
    // A deferred datagram's failed TX_WR write, completed before the read, is not the read's
    // error: it is counted lost, and the read goes ahead.
    let mut chip = Chip::new();
    chip.fail_txwr_once = true;
    let mut c = Ch394::new(Lazy { dev: Dev(chip), open: None, started: 0, fail: false });
    c.udp_send_deferred(5, [10, 0, 0, 1], 1035, &[1; 100]).unwrap();
    assert!(c.complete().is_err());
    assert_eq!((c.lost[5], c.failed_deferred[5]), (1, 1));
    assert_eq!(c.udp_recv(0, &mut [0u8; 64]), Ok(None));
}

#[test]
fn polling_loops_end_in_stuck_after_exactly_poll_limit_reads_the_net_task_bound() {
    // The net task sets poll_limit to g7250_radio::ddc::CHIP_POLL_LIMIT (200 reads, about 2 ms):
    // a command the chip never takes, or a counter that never reads the same twice, ends in
    // Stuck after that many reads, not the default 100000 (about 1 s against the 2 s watchdog).
    let mut c = chip();
    c.udp_open(2, 1026).unwrap();
    let mut d = c.release().0;
    d.cr_stuck = true;
    let t0 = d.transactions;
    let mut c = Ch394::new(Dev(d));
    c.poll_limit = 200;
    assert_eq!(c.udp_close(2), Err(Error::Stuck));
    let mut d = c.release().0;
    assert_eq!(d.transactions - t0, 1 + 200, "the CLOSE write, then 200 reads of Sn_CR");
    d.cr_stuck = false;
    d.rsr_moving = true;
    let t0 = d.transactions;
    let mut c = Ch394::new(Dev(d));
    c.poll_limit = 200;
    assert!(matches!(c.udp_recv(2, &mut [0u8; 64]), Err(Error::Stuck)));
    assert_eq!(c.release().0.transactions - t0, 1 + 200, "a first read, then 200 more that never agree");
}

/// keyed 48's P3 (openg7250's go): a poll of LONG_POLL_READS reads or more counts in long_polls,
/// a shorter one does not, and a Stuck poll counts; a counter read stable at once does not.
#[test]
fn a_poll_of_50_reads_or_more_counts_in_long_polls_a_shorter_one_does_not() {
    assert_eq!(LONG_POLL_READS, 50);
    let mut c = chip();
    c.udp_open(2, 1026).unwrap();
    assert_eq!(c.long_polls, 0, "commands taken at once");
    let mut d = c.release().0;
    // Held for 48 reads: taken at the 49th, not long.
    d.cr_hold = LONG_POLL_READS - 2;
    let mut c = Ch394::new(Dev(d));
    c.poll_limit = 200;
    c.udp_close(2).unwrap();
    assert_eq!(c.long_polls, 0, "49 reads");
    // Held for 49: taken at the 50th, long.
    let mut d = c.release().0;
    d.cr_hold = LONG_POLL_READS - 1;
    let t0 = d.transactions;
    let mut c = Ch394::new(Dev(d));
    c.poll_limit = 200;
    c.udp_close(2).unwrap();
    assert_eq!(c.long_polls, 1, "50 reads");
    let mut d = c.release().0;
    assert_eq!(d.transactions - t0, 1 + LONG_POLL_READS + 1, "the CLOSE write, 50 reads of Sn_CR, the IR clear");
    // Never taken: Stuck after poll_limit reads, counted.
    d.cr_hold = 0;
    d.cr_stuck = true;
    let mut c = Ch394::new(Dev(d));
    c.poll_limit = 200;
    assert_eq!(c.udp_close(2), Err(Error::Stuck));
    assert_eq!(c.long_polls, 1, "a new driver starts at 0; this Stuck counts once");
    // A 16-bit counter that never holds still: Stuck, counted.
    let mut d = c.release().0;
    d.cr_stuck = false;
    d.rsr_moving = true;
    let mut c = Ch394::new(Dev(d));
    c.poll_limit = 200;
    assert!(matches!(c.udp_recv(2, &mut [0u8; 64]), Err(Error::Stuck)));
    assert_eq!(c.long_polls, 1);
    // Read stable at once (the counter the moving model left behind): two reads, and the RECV
    // taken at once, not long.
    let mut d = c.release().0;
    d.rsr_moving = false;
    let mut c = Ch394::new(Dev(d));
    c.poll_limit = 200;
    assert!(c.udp_recv(2, &mut [0u8; 64]).is_ok());
    assert_eq!(c.long_polls, 0);
}

#[test]
fn a_send_behind_an_unfinished_one_is_dropped_and_counted_not_waited_for() {
    // 0054: a send waits at most send_wait_polls for the previous one on its socket (an ARP
    // under way), then drops and counts the new datagram.
    let mut c = chip();
    c.udp_open(1, 1025).unwrap();
    let mut d = c.release().0;
    d.hold_sendok = true;
    let mut c = Ch394::new(Dev(d));
    c.udp_send(1, [10, 0, 0, 1], 5000, &[1]).unwrap();
    assert!(matches!(c.udp_send(1, [10, 0, 0, 1], 5000, &[2]), Err(Error::Busy)));
    assert_eq!(c.dropped_busy[1], 1);
    // Another socket is not affected.
    c.udp_open(2, 1026).unwrap();
    // The first send ends: the next one goes out.
    let mut d = c.release().0;
    d.hold_sendok = false;
    d.sreg[1][0x02] |= 0x10;
    let mut c = Ch394::new(Dev(d));
    c.udp_send(1, [10, 0, 0, 1], 5000, &[3]).unwrap();
    let d = c.release().0;
    let sent: Vec<u8> = d.sent.iter().filter(|s| s.0 == 1).map(|s| s.3[0]).collect();
    assert_eq!(sent, vec![1, 3]);
}

#[test]
fn received_datagrams_raise_int_and_only_they() {
    // 0054 / T-B5-20: INT# wakes the net loop on a received datagram. Sn_INTE is RECV only (not
    // SEND_OK, cleared lazily), SINTE has every socket, and a read clears INT_RECV first.
    let mut c = chip();
    c.enable_recv_interrupts(0xFF).unwrap();
    c.udp_open(3, 1027).unwrap();
    let mut d = c.release().0;
    assert_eq!((d.common[0x16], d.common[0x18]), (0xC0, 0xFF));
    assert_eq!(d.sreg[3][0x2C], 0x04);
    d.sreg[3][0x02] = 0x04 | 0x10; // RECV and SEND_OK pending
    d.deliver(3, [10, 0, 0, 1], 5000, &[1, 2, 3]);
    let mut c = Ch394::new(Dev(d));
    let mut b = [0u8; 8];
    assert!(c.udp_recv(3, &mut b).unwrap().is_some());
    let d = c.release().0;
    assert_eq!(d.sreg[3][0x02] & 0x04, 0, "INT_RECV cleared by the read");
}

#[test]
fn rx_pending_reports_data_left_after_recv_cleared() {
    // Two datagrams arrive, one is read (which clears RECV): rx_pending still reports the socket,
    // so the net loop does not sleep with data in the buffer.
    let mut c = chip();
    c.udp_open(3, 1027).unwrap();
    c.udp_open(5, 7250).unwrap();
    let mut d = c.release().0;
    d.deliver(3, [10, 0, 0, 1], 5000, &[1, 2, 3]);
    d.deliver(3, [10, 0, 0, 1], 5000, &[4, 5, 6]);
    let mut c = Ch394::new(Dev(d));
    assert_eq!(c.rx_pending(0xFF).unwrap(), 1 << 3);
    let mut b = [0u8; 8];
    assert!(c.udp_recv(3, &mut b).unwrap().is_some());
    assert_eq!(c.rx_pending(0xFF).unwrap(), 1 << 3);
    assert_eq!(c.rx_pending(!(1 << 3)).unwrap(), 0, "only the sockets of the mask");
    assert!(c.udp_recv(3, &mut b).unwrap().is_some());
    assert_eq!(c.rx_pending(0xFF).unwrap(), 0);
}

#[test]
fn the_buffer_and_length_gates_at_their_boundaries_item_33() {
    // [CH394] 7.2.12-13: 16 KiB in a direction, and 16 for one socket, are allowed; one more is not.
    let mut c = chip();
    c.set_buffers([16, 0, 0, 0, 0, 0, 0, 0], [8, 8, 0, 0, 0, 0, 0, 0]).unwrap();
    assert!(matches!(c.set_buffers([16, 1, 0, 0, 0, 0, 0, 0], [2; 8]), Err(Error::TooLarge)), "17 KiB in total");
    // A datagram of exactly the socket's buffer and its free room is sent; one byte more is not.
    let mut c = chip();
    c.udp_open(0, 1024).unwrap();
    c.udp_send(0, [192, 168, 1, 5], 50000, &[7u8; 2048]).unwrap();
    let mut c = chip();
    c.udp_open(0, 1024).unwrap();
    assert!(matches!(c.udp_send(0, [192, 168, 1, 5], 50000, &[7u8; 2049]), Err(Error::TooLarge)));
    // An empty datagram: exactly its 8-byte header waits, and it is received (length 0).
    let mut c = chip();
    c.udp_open(0, 1024).unwrap();
    let mut d = c.release().0;
    d.deliver(0, [192, 168, 1, 5], 50000, &[]);
    let mut c = Ch394::new(Dev(d));
    let mut buf = [0u8; 16];
    let g = c.udp_recv(0, &mut buf).unwrap().expect("a header-only datagram");
    assert_eq!((g.src_port, g.len, g.truncated), (50000, 0, 0));
    assert_eq!(c.udp_recv(0, &mut buf).unwrap(), None);
    // MACRAW: exactly the 2-byte length of an empty frame waits, and it is received (0 bytes); a
    // frame of exactly the free room goes out, one byte more does not.
    let mut d = Chip::new();
    d.sreg[0][0x26..0x28].copy_from_slice(&2u16.to_be_bytes());
    let mut c = Ch394::new(Dev(d));
    assert_eq!(c.macraw_recv(&mut buf).unwrap(), Some(0));
    let mut c = chip();
    c.macraw_send(&[1u8; 2048]).unwrap();
    let mut c = chip();
    assert!(matches!(c.macraw_send(&[1u8; 2049]), Err(Error::TooLarge)));
}

#[test]
fn a_port_unreachable_is_taken_with_its_address_and_port_read_before_the_flag_is_cleared_t_b11_09() {
    // HIS 40 (CH394DS1 V1.2 7.1.7, 7.1.13-14): GINT bit 6 UNREACH (RW1Z, enabled by GINTE bit
    // 6), the address in UNIP 0x0028-0x002B, the port in UNPORT 0x002C-0x002D. The interrupt is
    // enabled with the IP conflict; take_irq reads both registers before it clears the flags.
    let mut c = chip();
    c.enable_recv_interrupts(0xFF).unwrap();
    let mut d = c.release().0;
    assert_eq!(d.common[0x16], 0xC0, "IP conflict and UNREACH raise INT#");
    d.common[0x15] = 0x40;
    d.common[0x28..0x2E].copy_from_slice(&[10, 0, 0, 5, 0xC3, 0x50]);
    let mut c = Ch394::new(Dev(d));
    let irq = c.take_irq().unwrap();
    assert_eq!(irq.flags, 0x40);
    assert_eq!(irq.unreach, Some(([10, 0, 0, 5], 50_000)));
    let d = c.release().0;
    assert_eq!(d.common[0x15], 0, "flag cleared");
    // With no UNREACH flag, the registers are not read; a conflict alone gives no address.
    let mut d = d;
    d.common[0x15] = 0x80;
    d.common[0x28..0x2E].copy_from_slice(&[10, 0, 0, 6, 0, 1]);
    let mut c = Ch394::new(Dev(d));
    let irq = c.take_irq().unwrap();
    assert_eq!((irq.flags, irq.unreach), (0x80, None));
    assert_eq!(c.take_irq().unwrap().flags, 0, "nothing left");
}

#[test]
fn a_plain_send_larger_than_the_free_room_is_refused_and_writes_nothing_one_that_fits_goes() {
    // The keyed status packet's cut (one Sn_TX_FSR read, the destination only on a change): a
    // datagram larger than the free room the chip reports is refused before anything is written,
    // so a full buffer is never overrun; one that fits goes, to its destination.
    let to = ([192, 168, 1, 5], 50_000u16);
    let mut c = chip();
    c.udp_open(1, 1025).unwrap();
    let mut d = c.release().0;
    d.sreg[1][0x20..0x22].copy_from_slice(&50u16.to_be_bytes());
    let wr = [d.sreg[1][0x24], d.sreg[1][0x25]];
    let mut c = Ch394::new(Dev(d));
    assert!(matches!(c.udp_send(1, to.0, to.1, &[9u8; 60]), Err(Error::TooLarge)));
    let d = c.release().0;
    assert!(d.sent.is_empty(), "nothing sent");
    assert_eq!([d.sreg[1][0x24], d.sreg[1][0x25]], wr, "TX_WR untouched: nothing written to the buffer");
    assert_eq!((d.dipr_writes[1], d.dport_writes[1]), (0, 0), "not even the destination");
    let mut c = Ch394::new(Dev(d));
    c.udp_send(1, to.0, to.1, &[7u8; 50]).unwrap();
    c.udp_send(1, to.0, to.1, &[8u8; 50]).unwrap();
    let d = c.release().0;
    assert_eq!(d.sent.iter().map(|x| (x.1, x.2, x.3.len())).collect::<Vec<_>>(), vec![(to.0, to.1, 50), (to.0, to.1, 50)]);
    assert_eq!((d.dipr_writes[1], d.dport_writes[1]), (1, 1), "the destination once");
    assert_eq!(d.fsr_reads[1], 3, "one read per datagram");
}

/// A chip with socket 4's read pointer at `rd` (to cross the 16-bit wrap) and datagrams of
/// `lens` bytes waiting on it.
fn recv_chip(rd: u16, lens: &[usize]) -> Chip {
    let mut d = Chip::new();
    d.sreg[4][0x28..0x2A].copy_from_slice(&rd.to_be_bytes());
    d.rx_base[4] = rd;
    for (k, &len) in lens.iter().enumerate() {
        let data: Vec<u8> = (0..len).map(|i| (i * 7 + k) as u8).collect();
        d.deliver(4, [192, 168, 1, 9], 50000 + k as u16, &data);
    }
    d.frames.clear();
    d
}

/// Item 3 (gate review 172): udp_recv_start and RecvPending::finish put on the bus exactly what
/// udp_recv does, transaction for transaction and byte for byte, in the same order, and give the
/// same datagrams and the same chip state, at every length (none, short, a DUC I&Q datagram's
/// 1444 bytes, more than the buffer) and across RX_RD's 16-bit wrap.
#[test]
fn a_started_and_finished_receive_is_udp_recv_on_the_bus_item_3() {
    for rd in [0u16, 0x0700, 0xFFF0, 0xFA00] {
        // What a socket of the model's 2 KiB holds (the board's 1029 has 4 KiB, two datagrams).
        for (lens, max) in [(vec![1444usize], 1444usize), (vec![1000, 1000], 1444), (vec![0, 3, 1444], 1444), (vec![1500], 1444), (vec![1444], 4), (vec![40, 1000], 64)] {
            let mut plain = Ch394::new(Dev(recv_chip(rd, &lens)));
            let mut split = Ch394::new(Dev(recv_chip(rd, &lens)));
            for _ in 0..=lens.len() {
                let mut a = vec![0u8; max];
                let mut b = vec![0u8; max];
                let da = plain.udp_recv(4, &mut a).unwrap();
                let db = match split.udp_recv_start(4, max).unwrap() {
                    Some(p) => {
                        let early = p.datagram();
                        let d = p.finish(&mut b).unwrap();
                        assert_eq!(early, d, "the header before the data");
                        Some(d)
                    }
                    None => None,
                };
                assert_eq!(da, db, "rd {rd:#x} lens {lens:?}");
                assert_eq!(a, b, "the data");
            }
            let (pa, pb) = (plain.release().0, split.release().0);
            assert_eq!(pa.frames, pb.frames, "the transcript, rd {rd:#x} lens {lens:?}");
            assert_eq!(pa.sreg[4], pb.sreg[4], "the socket's registers");
        }
    }
}

/// A RecvPending dropped without finish ends its read unused and leaves the datagram in the chip
/// (no RX_RD write, no RECV): the next receive reads it whole.
#[test]
fn a_receive_dropped_unfinished_leaves_the_datagram_in_the_chip_item_3() {
    let mut c = Ch394::new(Dev(recv_chip(0x0100, &[1444])));
    {
        let p = c.udp_recv_start(4, 1444).unwrap().unwrap();
        assert_eq!(p.datagram().len, 1444);
    }
    let mut b = vec![0u8; 1444];
    let d = c.udp_recv(4, &mut b).unwrap().unwrap();
    assert_eq!((d.len, d.truncated, d.src_port), (1444, 0, 50000));
    assert_eq!(b[..4], [0, 7, 14, 21]);
    assert_eq!(c.udp_recv(4, &mut b).unwrap(), None);
}
