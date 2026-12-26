# HIS gate review 362: the image set f3857a77 with the measurement image

Verdict: **CLEARED**, no findings. One note (N1, information).

Requested by openg7250 on 2026-12-26 for tonight's emulator reruns of the fixed rows. fw/v2-m4 and fw/v2-m1 are both at f3857a77.
- The source is cleared: 582f92ae and 41170c07 in 345, a977e4b8 and ef9bbf45 in 356, and 4822f093, 1d566f99, cd9a22ac, 3c7efd6e and f3857a77 in 358.
- Building the set adds nothing to the source.
- The copies checked are in g7250-fw-m4 .work/images/f3857a77-*. The logs are build-f3857a77-set.log and build-f3857a77-meas.log.

## Sums
- I recomputed every file against its sums file with my own script:
  - repro, SHA256SUMS: 26 of 26;
  - meas-release-check, SHA256SUMS: 26 of 26;
  - measurement: SHA256SUMS 7 of 7, and EMU-SHA256SUMS 8 of 8;
  - emu-keys, emu-ddc0 and emu-keys-ddc0, EMU-SHA256SUMS: 8 of 8 each.
- All nine sums in the request match a file:
  - repro: g7250.elf d8fa4b34..., app-a.bin b6906276..., app-b.bin f78f542f..., boot.bin a6450b3e..., first-install.bin c1c9e1bc... (each also in meas-release-check);
  - merged ELFs: emu-keys 42d5d4e9..., emu-ddc0 ff1429eb..., emu-keys-ddc0 f5c5fd58...;
  - g7250-boot.elf 79665def..., in all seven folders.
- The measurement job's release output (meas-release-check) has a SHA256SUMS equal byte for byte to the set's repro SHA256SUMS.

## BUILD.txt
- Every BUILD.txt reads revision f3857a770c, rustc 1.100.1 (20ddd0171 2026-11-25), --repro, m5cmini through rgate.
- build_pwr2 is true only in emu-keys and emu-keys-ddc0.
- build_prf3 is mode1 only in emu-keys and emu-keys-ddc0, and none elsewhere.
- measurement_build: true appears only in measurement.
- Both rgate jobs ended "DONE code 0" (after 5 and 7 minutes).

## DTCM, the bus listing, sizes
- p2::DUC sits at 0x20000000 (30160 B) and rx::RING at 0x20008e98 (14364 B), in DTCM, in all 8 application ELFs:
  - the set log has 16 lines: out, emu-keys, emu-ddc0 and emu-keys-ddc0, slots A and B;
  - the measurement log has 8 lines: out and out-measurement, A and B.
- **The bus listing.**
  - Each of the four listings' headers carries its ELF's sha256, which I recomputed. app-a emu-ddc0 is 19bd677792ba5b81..., as openg7250 says.
  - I ran fw-m4's bus_listing_check.py on the four listings myself. Result: OK, 18 dsb checked in each, and the read's cycle order holds 7 times (sample 6 and rest 1).
- **Flash:**

  | Image | Slot A | Slot B |
  |---|---|---|
  | release | 225548 (86.0 %) | 225580 (86.1 %) |
  | measurement | 231484 | 231484 (88.3 %) |
  | emu-keys | 233140 | 233140 (88.9 %) |
  | emu-ddc0 | 234844 | 234876 (89.6 %) |
  | emu-keys-ddc0 | 242388 | 242388 (92.5 %, WARN) |

  boot.elf is 34000 bytes.
- The release rise of +480 over ef9bbf45 is under openg7250's waiver, with a saving commit to follow (review 358).

## Clean-room
Nothing new to scan. The source was cleared in 345, 356 and 358. Building an image set adds no hardware fact and no stock item.

## Note
- **N1 (information).** emu-keys-ddc0 is now at 92.5 %, with 19756 bytes left and marked WARN. It was 92.4 % at 660a2a4e (review 334 N1). It is emulator-only, never a release, so this does not block, but the flash-saving commit after tonight's rerun helps it too.
