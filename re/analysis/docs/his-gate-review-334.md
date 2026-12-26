# HIS gate review 334: the image set 660a2a4e with the measurement image

Verdict: **CLEARED**, no findings. One note (N1), not blocking.

Requested by openg7250 on 2026-12-26 for 0152's margin count. fw/v2-m4 and fw/v2-m1 are both at
660a2a4e, which review 333 cleared. The set adds nothing to the source. Over 6185106c it carries:
- B6's build_pwr2 line;
- fix (4)'s tests;
- TX lock audit section 12;
- cut 0;
- the keyed interval from the key sequence's first step (db509927), with the 303 order check;
- cuts T2, T3, T4, S3, S5 and T6;
- the T-B10-51 break-in fix.

T5 is not in it.

The copies checked are in g7250-fw-m4 .work/images/660a2a4e-*. The logs checked are
build-660a2a4e-set.log and build-660a2a4e-meas.log.

## Sums
- I recomputed every file against its sums file with my own script:
  - repro, SHA256SUMS: 26 of 26;
  - meas-release-check, SHA256SUMS: 26 of 26;
  - measurement: SHA256SUMS 7 of 7, and EMU-SHA256SUMS 8 of 8;
  - emu-keys, emu-ddc0 and emu-keys-ddc0, EMU-SHA256SUMS: 8 of 8 each.
- All eight sums in the request match a file:
  - repro: g7250.elf 1b88a02c..., app-a.bin 4518db3e..., app-b.bin 5b89cc8e..., boot.bin 64292b92..., first-install.bin 58256770... (each also in meas-release-check);
  - merged ELFs: emu-keys a6f96198..., emu-ddc0 74d5474c..., emu-keys-ddc0 c31f671f....
- g7250-boot.elf has the same sum, 1e4392be..., in every folder.
- The measurement job's release output (meas-release-check) has a SHA256SUMS equal byte for byte to the set's repro SHA256SUMS.

## BUILD.txt
- Every folder reads "revision: 660a2a4e34". Every build used rustc 1.100.1 with --repro, on m5cmini through rgate.
- build_pwr2 is true in emu-keys and emu-keys-ddc0. It is false in repro, meas-release-check, emu-ddc0 and measurement. This matches B6 as cleared in 294.
- build_prf3 is mode1 in emu-keys and emu-keys-ddc0, and none elsewhere.
- The measurement folder has measurement_build: true, build_prf3: none, build_pwr2: false.
- Both rgate jobs ended "DONE code 0": the set after 22 minutes, the measurement image after 17.

## DTCM, the bus listing, sizes
- p2::DUC sits at 0x20000000 (30160 B) and rx::RING at 0x20008e98 (14364 B), in DTCM, in all 8 application ELFs:
  - out, emu-keys, emu-ddc0 and emu-keys-ddc0 in the set log;
  - out-measurement in the measurement log;
  - slots A and B each.
- **The bus listing.**
  - The header of app-a emu-ddc0 is 4a476b92..., which equals its ELF's sha256. The headers of app-b emu-ddc0 and of both emu-keys-ddc0 listings also equal their ELFs' sums.
  - I ran fw-m4's .work/scripts/bus_listing_check.py on the four listings myself. Result: OK, 18 dsb checked in each, and the read's cycle order holds 7 times (sample 6 and rest 1).
- **Flash:**

  | Image | Slot A | Slot B |
  |---|---|---|
  | release | 225068 | 225100 (85.9 %) |
  | measurement | 230988 | 230956 (88.1 %) |
  | emu-keys | 232836 | 232868 |
  | emu-ddc0 | 234012 | 234012 |
  | emu-keys-ddc0 | 242148 | 242148 (92.4 %, WARN) |

  boot.elf is 34000 bytes.

## Clean-room
Nothing new to scan. The source is 660a2a4e, cleared in 333 and earlier. Building an image set adds no hardware fact and no stock item.

## Note
- **N1 (information).** The emu-keys-ddc0 images are at 92.4 % flash, with 19996 bytes left, and build.sh marks them WARN. They are emulator-only images, never a release and never on a radio, so this does not block. It is the tightest image in the set if later cuts or fixes add code.
