// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! Level-1 P2 host client (spec part B, B5 to B10): the packets, the register map and a
//! session. The measurement tools of Annex P are built on it.

pub mod ddcseq;
pub mod packets;
pub mod regs;
pub mod session;
pub mod timeline;
