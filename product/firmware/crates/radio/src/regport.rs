// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! The 7250 register port's dispatch (B8): a register (memory-mapped) packet from the subnet
//! check to the answer's destination, apart from the board's sends and its fault latch.
//!
//! - [`Dispatch::receive`]: the subnet in force (B11.15), Table B11-1 and B8.5
//!   ([`crate::reggate::before`]), the old owner's notice (A2.4), and the register map
//!   ([`RegMap::handle`]). The session is only read: a register packet never starts a session,
//!   takes one over or feeds its watchdog, and the requesting port does not become the owner
//!   (B4.5; D11; T-B4-04, T-B4-13).
//! - [`route`]: where the answer goes: nowhere when empty, the slow-link extra (B5.8), the
//!   limits on answers to non-owners (B4.4 item 3, B8.5; [`crate::reggate::AnswerLimits`]), and the
//!   owner's or the non-owner counter (B2.7).
//!
//! The board (p2.rs `register_packet`) sends, counts the drops, clears its fault latch after an
//! accepted `FAULT_CLEAR`, unkeys at a mode class change and pushes `TX_STATE` between the two.

use crate::notice::{Notice, Notices};
use crate::reggate::{self, AnswerLimits};
use crate::regmap::{Answer, Pair, RegMap, WriteCtx};
use crate::session::{Addr, OwnSubnet, Session, SlowLinkAnswer, SUBNET_7250};
use g7250_safety::keypath::{KeyPath, Keyer};
use g7250_safety::tx::{ArmContext, KeyContext, TxCore};

/// What became of a register packet (the board counts the drops).
pub enum Received {
    /// From outside the subnet in force: no answer (B11.15; counted by [`OwnSubnet`]).
    Outside,
    /// Shorter than a register packet: dropped and counted (Table B11-1).
    Short,
    /// From port 7250 of another host (another G7250): dropped and counted (B8.5).
    From7250,
    /// Handled by the register map; `owner`: from the session's owner.
    Handled { owner: bool, ans: Answer },
}

/// The parts of the radio a register packet reaches. The session is shared, never mutable.
pub struct Dispatch<'a, R: Keyer> {
    pub session: &'a Session,
    pub subnet: &'a mut OwnSubnet,
    pub notices: &'a mut Notices,
    pub regs: &'a mut RegMap,
    pub tx: &'a mut TxCore,
    pub rf: &'a mut R,
    pub path: &'a mut KeyPath,
    /// The arm and key facts, as the board has them before the packet.
    pub arm: ArmContext,
    pub key: KeyContext,
    /// A firmware update is in progress (`BUSY` first, B8.4).
    pub busy: bool,
}

impl<R: Keyer> Dispatch<'_, R> {
    /// One register packet from `from`. `notice` sends one copy of the old owner's notice
    /// (A2.4), before the packet is handled.
    pub fn receive(&mut self, from: Addr, p: &[u8], now: u64, notice: impl FnOnce(&mut Notice)) -> Received {
        // B11.15: no register answer to a source outside the subnet.
        if !self.subnet.admit(SUBNET_7250, from) {
            return Received::Outside;
        }
        let owner = self.session.owner() == Some(from);
        // Table B11-1 and B8.5.
        match reggate::before(p.len(), owner, from) {
            reggate::Before::Short => return Received::Short,
            reggate::Before::From7250 => return Received::From7250,
            reggate::Before::Handle => {}
        }
        if !owner {
            if let Some(n) = self.notices.old_owner_packet(from, now) {
                notice(n);
            }
        }
        let mut c = WriteCtx { from_owner: owner, busy: self.busy, tx: &mut *self.tx, rf: &mut *self.rf, arm: self.arm, key: self.key, path: &mut *self.path, now };
        let ans = self.regs.handle(p, &mut c);
        Received::Handled { owner, ans }
    }
}

/// Where the answer goes (B8.4, B8.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dest {
    /// No pairs: no answer.
    Nothing,
    /// Over the record limit of B4.4 item 3: dropped and counted.
    DropRecord,
    /// Over the `NOT_OWNER` limit of B8.5: dropped and counted.
    DropNotOwner,
    /// To the owner's register destination, on the owner's counter.
    Owner(Addr),
    /// To the request's source, on the non-owner counter.
    Other(Addr),
}

/// The answer's route: `extra`, the slow-link answer to send to the source first on the
/// non-owner counter (B5.8), then `dest`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Route {
    pub extra: Option<[Pair; 2]>,
    pub dest: Dest,
}

/// The route of a handled packet's answer.
#[allow(clippy::too_many_arguments)]
pub fn route(session: &Session, refused: &mut SlowLinkAnswer, limits: &mut AnswerLimits, owner: bool, from: Addr, ans: &Answer, link_ok: bool, link_status: u32, now: u64) -> Route {
    if ans.pairs.is_empty() {
        return Route { extra: None, dest: Dest::Nothing };
    }
    let to = if owner { session.register_destination().unwrap_or(from) } else { from };
    // B5.8: on a slow link a CAP_REQUEST is answered with LINK_STATUS and STREAM_STATUS too,
    // under the run requests' limit, and in addition with the record below (B4.4).
    let extra = if ans.record_sent && !link_ok { refused.answer(from, now, link_status) } else { None };
    // B4.4 item 3 and B8.5: the limits on answers to non-owners.
    let dest = match limits.after(owner, from, now, ans.record_sent, ans.not_owner) {
        reggate::After::DropRecord => Dest::DropRecord,
        reggate::After::DropNotOwner => Dest::DropNotOwner,
        reggate::After::Send if owner => Dest::Owner(to),
        reggate::After::Send => Dest::Other(to),
    };
    Route { extra, dest }
}
