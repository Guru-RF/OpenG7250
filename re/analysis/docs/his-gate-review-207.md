# HIS gate review 207: image set 4a77bf73, with bus listings from its own ELFs

Requested by openg7250, 2026-12-21. The commit is 4a77bf73, the cleared fw head (review 206), on
fw/v2-m1 and fw/v2-m4. It was built by name in one rgate job: --repro with the three
emulator-only images, exit 0. Cleared HIS base: his/next 4333c01a.

I checked it with the review 200 script, setting this id and the 17 hashes from the request
(.work/clean-room/r207/imgcheck.py).

## Sums and logs

**Sums:**
- shasum -c in the shared copy and in fw-m4's copy:
  - repro: 26 of 26, with the switch-back pair in test/;
  - emu-keys, emu-ddc0 and emu-keys-ddc0: 8 of 8 each.
- The sums files are identical in both copies.
- All 17 given hashes appear in the sums, in build-4a77bf73-set.log and in
  rgate-image-4a77bf73-set.raw.

**The build log and the .raw** each show:
- "no test text" x18;
- "out/ holds exactly what SHA256SUMS lists" x1;
- "is refused as a product image" x6;
- "marked a test image and refused for a first install" x3;
- 24 warning lines, the known 12 max_value warnings;
- check-ramfunc: 24 lines, all "no branch out of RAM".

The .raw also has "rgate: ended DONE code 0" and ==COMMIT== 4a77bf73d943b739b75524433a2cce52560661d0.

## BUILD.txt, check-dtcm

Every set shows revision 4a77bf73d9. The markers:

| Set | Markers |
|---|---|
| repro | build_prf3 none |
| emu-keys | emu_keys_build true, build_prf3 mode1 |
| emu-ddc0 | emu_ddc0_build true, build_prf3 none |
| emu-keys-ddc0 | both emulator markers, ddc0_keyed_max 48, build_prf3 mode1 |

- The only file whose hash is shared between sets is g7250-boot.elf.
- check-dtcm: "p2::DUC in DTCM" x8 and "rx::RING in DTCM" x8, no FAIL.

## Bus listings (review 204 O1, review 206 O1)

There are four listings: BUS-LISTING-g7250-app-{a,b}-{emu-ddc0,emu-keys-ddc0}.txt. Each header's
sha256 equals the sha256 of its ELF in the set; I checked all four, not only app-a emu-ddc0. The
listings are not in EMU-SHA256SUMS. They are evidence next to the images, tied to them by the ELF
hash in the header.

I parsed each listing myself. Each has 18 DSBs: 14 in Bus::read and 4 in Bus::command.

At every DSB:
- **Before it:** a GPIOE store, then a GPIOE read-back (ODR at +20 after a BSRR store at +24, or
  MODER at +0 after a MODER store), with only register operations in between.
- **Right after it:** the chain, two `adds r, r, #1` on one register (K = 1, the emulator's
  permit), each the result of the one before. The last chain in command is the 32-bit `adds.w ip`
  form, also dependent.

**Bus::command, in full:**
1. The FORBIDDEN_COMMANDS search runs at run time; P2-3 was not taken.
2. Data BSRR, ODR, dsb, chain (turnaround).
3. MODER to outputs, MODER read-back, dsb, chain (set-up).
4. CMD and STB stores, ODR, dsb, chain (strobe).
5. STB and CMD back.
6. MODER to inputs, MODER read-back, dsb, chain (turnaround).

In step 4, the compiler put `it`, `movne` and `movs` (register only) between the ODR read-back and
the DSB, as fw-m4 reports. The GPIOE access, the DSB and the chain keep the pinned order. This is
the order HIS 80's "Bus cycle" requires: outputs only while the MCU drives, inputs again after STB
is back.

**Bus::read:** 362 bytes, seven read cycles (the unrolled sample's six and the leftover loop's
one). Each IDR read sits between the STB-active and STB-back stores.

Review 204 O1 and review 206 O1 are closed for this set. The repro and emu-keys ELFs have no bus
routines; CLEARED is None.

## Size

Slot A:

| Set | Slot A | Warning |
|---|---|---|
| repro | 228772 (87.3 %) | none; as at 4a77bf73's full line |
| emu-keys | 236212 (90.1 %) | WARN, new: past 90 % for the first time (89.9 % at f7a89436) |
| emu-ddc0 | 238036 (90.8 %) | WARN |
| emu-keys-ddc0 | 245460 (93.6 %) | WARN |

The new emu-keys WARN is an emulator-only image, so it is not a finding. AXI RAM is 58.4 to
58.5 % in all four sets.

## Verdict

CLEARED, no findings. The image set 4a77bf73 is cleared.

Still open:
- review 201 O2 and review 202 O2, with this set's emu-keys-ddc0 runs;
- review 205 O2, in the next count;
- review 206 O2, in the radio plan.
