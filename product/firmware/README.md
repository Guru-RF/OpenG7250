# G7250 main-unit firmware

New firmware for the main unit of the Xiegu G7250. It implements the network interface
G7250-P2 (level 1) and later TCI with on-board DSP (level 2), as specified in `product/spec/`.

- Status: **build phase for r1.0: M1 to M5 in code, run on the emulator in counted runs, not yet
  on the radio.** Transmit is locked: every arm is answered `NOT_CALIBRATED` and record `tx` bit
  4 reads 0 until the unit's Annex P values are measured (ON8ST, 2026-11-20; 0036). DDC0 is not
  offered until the FPGA bus is cleared ([HIS] HIS 80) and P-RX-2 is set (0060). The map of the
  code is `ARCHITECTURE.md`; open questions: `docs/questions.md`.
- Only the main unit is reflashed. The controller keeps its stock firmware, and CTRL stays idle
  (decision 0023).

## Layout of this folder

| Path | What | Target |
|---|---|---|
| `crates/layout` | flash layout, write guard, EEPROM guard, image header, slot choice | host + MCU |
| `crates/safety` | the RF safe state as data; the transmit gate (`tx`) | host + MCU |
| `crates/proto` | **the protocol crate shared with `g7250ctl` (0037)**: management channel (`mgmt`: header and framing checks of A1.4, commands and status codes with their priority, HMAC-SHA256 trailer, every Annex M payload, both directions), discovery, rate limits, network configuration, DHCP messages. `no_std`, no allocation. `g7250ctl` uses it as a path dependency (`product/firmware/crates/proto`) | host + MCU |
| `crates/ch394` | CH394 driver (registers as the W5500's, by our comparison: HIS 40), UDP | host + MCU |
| `tools/imgtool` | seal, check and merge images | host |
| `board/common` | raw-register board support: safe state, watchdog, console, reset cause | MCU |
| `board/boot` | boot stage at 0x08020000 | MCU |
| `board/app` | application (slot A, or slot B with `--features slot-b`) | MCU |
| `board/vendor` | embassy-stm32 0.6.0 with one patch: no backup-domain access (`board/vendor/README.md`) | MCU |
| `docs/` | flash layout and boot, emulator run, open questions | |
| `ARCHITECTURE.md` | the map of the code: crates, board tasks, boot stage, update path, safety core, build checks, each with its spec sections | |
| `SAFETY.md` | the safety case: each hazard, the rule that guards it, its spec section, and the host and emulator tests that show it; what only the radio can show | |
| `CHANGELOG.md` | what changed toward r1.0, with the commits and the decisions each rests on | |

## Build

Needs Rust 1.100.1 exactly, with the `thumbv7em-none-eabihf` target (`rust-toolchain.toml`;
rustup installs it on first use) and
`shasum`. `./build.sh` runs the host tests (`cargo test`, and those of the measurement build
of 0105 with `--features measurement`), builds the boot stage and both application builds
(and the measurement build as a check only: nothing of it goes into `out/`), seals and checks them (`g7250-imgtool`: every loadable byte inside its own
region, never in sector 0) and writes `out/` (`docs/memory-layout.md`, "Outputs").

The images are the same bit for bit for the same commit when it is built with rustc 1.100.1 by
`./build.sh --repro`. One workspace (`Cargo.toml` here) holds every crate, the board's included
(its default members are the host crates, so `cargo test` here builds no board crate): Cargo
derives the symbol hashes of the crates from their path inside the workspace, not from where the
checkout is. A plain `./build.sh` writes the checkout's own path into the images (panic locations
and debug information), so two checkouts at different paths give images that behave the same but
differ in those bytes. `build.sh` prints its own path and commit in its report (`== built in`,
`== revision`).

`./build.sh --repro` gives the same images on any builder and at any path: it copies the committed
tree (no changes to tracked files; untracked files, such as other jobs' logs in a shared clone, do
not count, as they are not in the commit) to `g7250-build-<commit>` under the temporary folder
(`$TMPDIR`, else `/tmp`), has rustc write that copy's path as the fixed name `/g7250-build` and the builder's cargo home
(`$CARGO_HOME`, else `~/.cargo`: the registry crates' sources) as `/cargo-home`
(`--remap-path-prefix`, in a cargo config at the copy's top), so no path of the builder is in any
image, its debug information included; builds there, copies `out/` back and
removes the copy. A plain `./build.sh` builds where the tree is, as before.

## Language and toolchain (decision 0033, proposed)

Rust, `no_std`, on Embassy (`embassy-stm32`). Hardware drivers are written against
`embedded-hal` traits, so that protocol and state code also builds and is tested on the host
(`cargo test`), with test inputs written from the spec only.

The reference model (`product/refmodel/`) is independent of this firmware (0037). It is never a
code dependency: no crate, file or test of the firmware imports, reads or copies from it. It
appears only as a network peer in black-box interoperability tests (the `testbench/` runs
against the model and against the firmware over the network). The protocol crate
(`crates/proto`) is shared with `g7250ctl`, not with the model.

## Inputs

| Input | What it gives |
|---|---|
| `product/spec/spec/network-interface.md` | the network interface: parts A (management, safety core) and B (G7250-P2) |
| `product/spec/spec/part-c-tci-profile.md` | the TCI profile (level 2) |
| `product/spec/spec/register-map.yaml` | the G7250 register map (generated from the spec) |
| `his/` in the umbrella repository, cleared commits only | hardware facts: parts, pins, buses, safe states |
| `product/spec/decisions/` | design choices, one file each |

Clean room: the firmware is built only from these inputs and public datasheets. Never from
the reverse-engineering side (`re/`), from disassembly or from stock firmware.

## Platform rules from the HIS

Every rule below is a MUST from the HIS (cleared at `d199d33`; first listed at `2a38b7f`). They are listed so that nobody starts
without them; the HIS section is the authority.

- **Image placement** (HIS 10): the image starts at 0x08020000 with its vector table there.
- **Leave the vendor path intact** (HIS 15): never write sector 0 (0x08000000–0x0801FFFF), never
  change the option bytes, treat the EEPROM at I²C1 0x50 as read-only, do not use the Backup
  SRAM or the RTC backup registers.
- **FPGA** (HIS 15): it configures itself; never touch its configuration flash.
- **Safe state first** (HIS 85): set the RF control pins to their safe state before anything else
  in the RF section, and return to it whenever not transmitting. Bias DAC channels 2, 7, 8 at 0
  when not transmitting.
- **CTRL idle** (HIS 70): never transmit on USART2; keep PD5 high or high-impedance, never low.
- **Power** (HIS 20): switching off is the Main's job (power key PH5, power hold PH9; both
  HYPOTHESIS). Never enable a PMIC rail the HIS lists as off, never raise a listed rail.
- **FPGA bus** (HIS 80): never send commands 0x05/0x06, 0x09/0x0A.

## Structure (decision 0028, spec A1.8)

- a **boot stage** at 0x08020000 that picks one of two image slots and is never updated over
  the network; it writes only the boot record (a trial attempt before a trial start, a
  rollback; A1.8 U-6);
- two **image slots** of 256 KiB (sectors 2–3 and 4–5);
- the **store** (configuration, calibration set, secret, boot record, boot counter, staging
  mark) in sectors 6 and 7, used in turn (A1.8 "Store location"; 0061). The log (A1.7) is a ring
  in RAM kept over every reset without power loss, not in flash;
- a **streaming installer** that runs from RAM and writes an owner-supplied stock image over
  the network (spec A1.8a item 3): not built yet, so `UPDATE_BEGIN` with the foreign-image flag
  is answered 56.

The flash layout and the boot sequence are in `docs/memory-layout.md`.

## Before the first flash

Every image is first tested in full on the RE side's emulator, as a black box: the product side
delivers the ELF and the spec-based tests and gets back pass or fail and the image's own
console and network output only (decision 0034, proposed). What to run and what passes:
`docs/emulator-run.md`.

The rollback drill F1 on the real radio (HIS 15; P-SYS-5, HIS-19) must show that the vendor path
through the controller can install both a stock image and an image of this firmware. This
firmware is not installed on a radio before F1 has passed.

## Install, update and restore

The owner's steps are in spec's release notes (`analysis/release-notes-r1.0-draft.md`, section
4); this is what the firmware gives for each.

**First install** (stock to this firmware), through the controller's vendor update path (USB
drive and update menu; [HIS] HIS 15), the only step that needs the controller:
1. Keep your own copy of the stock image: this project ships none (A1.8a item 10).
2. Install `out/g7250.elf`, the boot stage and slot A in one file (0034), or the sealed
   `out/g7250-boot.bin` and `out/g7250-app-a.bin`, in the form the vendor path accepts (A1.8a item
   9; open until F1).
3. Set the management secret with g7250ctl at once: with no secret, a first-secret window of
   300 s opens when the network is up, and a restart opens a fresh one (A1.10). Anyone on the LAN
   during the window can claim the radio.
4. Check: discovery shows board type 200, `IDENTIFY` the firmware version and no calibration set,
   the record `tx` bit 4 = 0.

**Calibration** (once per unit): `SET_CALIBRATION` writes the unit's set (A1.12); it is refused
while a P2 session runs and applies from the next session. Read it back with `GET_CALIBRATION`
and keep a copy: a return to stock loses it.

**Updates**, over the management channel with g7250ctl, no controller (A1.8):
- send the package for the slot that is not running: `out/g7250-<version>-slot-a.g7pk` when slot
  B runs, `-slot-b.g7pk` when slot A runs (0071); one for the running slot is refused (T-A1-67).
  `IDENTIFY` tag 23 names the running slot;
- the image is checked as it goes in (hardware id, CRC-32 per block) and by `UPDATE_VERIFY`
  (SHA-256, the image check of 0067), then activated: one record in the store and a restart;
- it starts as a trial: it confirms itself after 10 s with the network up, the watchdog served
  and no class 2 fault; a trial not confirmed 60 s after its start, or that hangs, crashes or
  loses power first, rolls back to the previous image at the next start (U-6; 0044). Arms are
  refused with `MAINTENANCE` until it is confirmed;
- an older version needs the downgrade flag; an update is refused while TX is armed or keyed
  (B2.3 "Flash work"; 0055);
- kept over an update: the configuration (with the persistent C-3 limits), the calibration set
  and the secret, at every power cut too (`crates/update` tests); the counters of A3.5 are kept
  over its restarts, not over a power loss.

**Return to stock:**
- over the network: not in this firmware yet (the installer above; answered 56). The spec's
  route (A1.8a item 3) also waits for F1;
- through the controller: the vendor update path stays intact, since this firmware never writes
  sector 0 or the option bytes (A1.8a item 1). Read `GET_CALIBRATION` first;
- a later re-install of this firmware goes through the controller again (A1.8a item 9).

## Licence

MIT (decision 0151): Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST; further holders per
part in the repository's `LICENSES.md`. Third-party code keeps its own licence: the vendored
`board/vendor/embassy-stm32-0.6.0` is MIT OR Apache-2.0, and `DEPENDENCIES.md` lists every crate.
