// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The packages that leave the build, through the update path the radio runs (A1.8; 0043, 0067,
//! 0071). `build.sh` runs this test on its own `out/` (G7250_PKG_DIR): each
//! `g7250-<version>-slot-<a|b>.g7pk` is checked as a host checks a file (proto
//! `parse_package_file`), then staged block by block and verified by the stager on a model of the
//! flash and the store:
//! - with the other slot running it is accepted and verifies;
//! - with its own slot running it is refused at UPDATE_BEGIN (63);
//! - with one byte of its image flipped (the CRC of the block still matching, as a corruption
//!   before the block was framed) UPDATE_VERIFY refuses it;
//! - the build's test packages (bad hardware id, kind, entry vector) pass UPDATE_BEGIN and fail
//!   UPDATE_VERIFY on their image check.
//!
//! Without G7250_PKG_DIR (a plain `cargo test`) there is nothing to check, and it says so.

use g7250_layout::{Range, STORE, Slot, Writer};
use g7250_proto::mgmt::payload::Package;
use g7250_proto::mgmt_host::parse_package_file;
use g7250_store::{FlashIo, Store};
use g7250_update::stage::{self, Offer, Refusal, Running, Stager};

const APP_RAM: Range = Range::new(0x2400_0000, 0x2402_0000);
/// The application area, sectors 1-7.
const AREA: Range = Range::new(0x0802_0000, 0x0810_0000);
const SECTOR: u32 = 128 * 1024;

/// Flash of the application area: erased bytes 0xFF, a program writes, an erase clears a sector.
struct Mem(Vec<u8>);

impl Mem {
    fn new() -> Self {
        Mem(vec![0xFF; AREA.len() as usize])
    }
    fn at(&self, addr: u32) -> usize {
        (addr - AREA.start) as usize
    }
}

impl FlashIo for Mem {
    type Error = ();
    fn read(&mut self, addr: u32, buf: &mut [u8]) -> Result<(), ()> {
        let a = self.at(addr);
        buf.copy_from_slice(self.0.get(a..a + buf.len()).ok_or(())?);
        Ok(())
    }
    fn program(&mut self, addr: u32, data: &[u8]) -> Result<(), ()> {
        let a = self.at(addr);
        self.0.get_mut(a..a + data.len()).ok_or(())?.copy_from_slice(data);
        Ok(())
    }
    fn erase_sector(&mut self, addr: u32) -> Result<(), ()> {
        let a = self.at(addr - (addr - AREA.start) % SECTOR);
        self.0[a..a + SECTOR as usize].fill(0xFF);
        Ok(())
    }
}

fn offer(p: &Package) -> Offer {
    Offer {
        foreign: false,
        downgrade: false,
        header_version: p.header_version,
        component: p.component,
        hardware_id: p.hardware_id,
        min_hw_revision: p.min_hw_revision,
        version: g7250_layout::header::version(p.version.major, p.version.minor, p.version.build),
        length: p.length,
        sha256: p.sha256,
        signature_len: p.signature_len,
        target_slot: p.target_slot,
    }
}

/// UPDATE_BEGIN, every block, UPDATE_VERIFY, as the board drives them (board update.rs), with
/// `run` running; `image` is what is sent.
fn stage_and_verify(p: &Package, image: &[u8], run: Slot) -> Result<[u8; 32], Refusal> {
    let run = Running { slot: run, version: 0, hw_revision: 0, trial: false, app_ram: APP_RAM, on_emulator: || false };
    let mut store = Store::open(Mem::new(), Writer::Application { running: run.slot }).map_err(|_| Refusal::VerifyFailed)?;
    const { assert!(STORE.start >= AREA.start && STORE.end <= AREA.end) };
    let mut io = Mem::new();
    let mut g = Stager::new();
    let n = g.begin(&offer(p), &run, 0)?;
    for b in 0..n {
        let d = &image[(b * stage::BLOCK) as usize..((b + 1) * stage::BLOCK).min(image.len() as u32) as usize];
        g.block_marked(Some(&mut store), &mut io, &run, b, true, d, 1)?;
    }
    g.verify_marked(Some(&mut store), &mut io, &run, 2)
}

fn other(s: Slot) -> Slot {
    s.other()
}

#[test]
fn the_built_packages_are_the_ones_the_update_path_trusts() {
    let Some(dir) = std::env::var_os("G7250_PKG_DIR") else {
        eprintln!("G7250_PKG_DIR not set: no built packages to check (build.sh sets it to its out/)");
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    let mut pkgs: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|x| x == "g7pk")).collect();
    pkgs.sort();
    let names: Vec<String> = pkgs.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
    assert_eq!(names.len(), 2, "one package per slot in {}: {names:?}", dir.display());
    for (path, name) in pkgs.iter().zip(&names) {
        let file = std::fs::read(path).unwrap();
        let (p, image) = parse_package_file(&file).unwrap_or_else(|e| panic!("{name}: not a good package file: {e:?}"));
        let target = match p.target_slot {
            1 => Slot::A,
            2 => Slot::B,
            t => panic!("{name}: target slot {t}"),
        };
        assert!(name.ends_with(if target == Slot::A { "-slot-a.g7pk" } else { "-slot-b.g7pk" }), "{name}: its name and its target slot agree (0071)");
        // The other slot running: accepted, and the verify gives the package's hash.
        assert_eq!(stage_and_verify(&p, image, other(target)), Ok(p.sha256), "{name}: with slot {:?} running", other(target));
        // Its own slot running: refused at UPDATE_BEGIN.
        assert_eq!(stage_and_verify(&p, image, target), Err(Refusal::RunningSlot), "{name}: with its own slot running");
        // One byte of the image flipped, at the start, in the middle and at the end.
        for at in [8, image.len() / 2, image.len() - 1] {
            let mut bad = image.to_vec();
            bad[at] ^= 0x01;
            assert_eq!(stage_and_verify(&p, &bad, other(target)), Err(Refusal::VerifyFailed), "{name}: byte {at} flipped");
        }
    }
    // The build's test packages (0067; T-A1-88): each breaks one item of the image check.
    let test = dir.join("test");
    for case in ["bad-hw", "bad-kind", "bad-entry"] {
        for (slot, s) in [(Slot::A, "a"), (Slot::B, "b")] {
            let path = test.join(format!("g7250-test-{case}-{s}.pkg"));
            let file = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            let (p, image) = parse_package_file(&file).unwrap_or_else(|e| panic!("{case}-{s}: {e:?}"));
            assert_eq!(stage_and_verify(&p, image, other(slot)), Err(Refusal::VerifyFailed), "{case}-{s}: refused at UPDATE_VERIFY");
        }
    }
}
