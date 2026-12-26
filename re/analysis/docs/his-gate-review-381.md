# HIS gate review 381: the image set 07d02618 with the measurement image

Verdict: **CLEARED for emulator reruns only**, no findings. **Not for radio keying.** Release notes section 6 (review 380) and check (g) hold: no radio keying from cd9a22ac on until the T-A3-81 order question is settled by emu's store-exact rerun and reviewed.

Requested by openg7250 on 2026-12-27. fw/v2-m4 and fw/v2-m1 are both at 07d02618.
- The source is cleared: 07d02618 in 378, 09dc1edd in 374, 40b6f87d in 369, 371fe598 in 366, and the rest in 345 to 362.
- The copies checked are the shared set (the shared image folder, 07d02618-*) and fw-m4's own copies, including meas-release-check.
- The logs are build-07d02618-set.log and build-07d02618-meas.log.

## Sums
- I recomputed every file against its sums file with my own script:
  - repro, SHA256SUMS: 26 of 26;
  - meas-release-check (fw-m4's copy), SHA256SUMS: 26 of 26;
  - measurement: SHA256SUMS 7 of 7, and EMU-SHA256SUMS 8 of 8;
  - emu-keys, emu-ddc0 and emu-keys-ddc0, EMU-SHA256SUMS: 8 of 8 each.
- The measurement job's release output has a SHA256SUMS equal byte for byte to repro's.
- The shared repro SHA256SUMS equals fw-m4's.

## BUILD.txt
- All five folders read revision 07d0261895.
- build_pwr2 is true and build_prf3 mode1 only in emu-keys and emu-keys-ddc0.
- measurement_build: true appears only in measurement.
- Both rgate jobs ended "DONE code 0" (after 5 and 7 minutes).

## DTCM, the bus listing, sizes
- **DTCM:** the set log has 16 placement lines and the measurement log has 8, covering all 8 application ELFs (p2::DUC and rx::RING in DTCM, as in 362).
- **The bus listing.** Each of the four listings' headers carries its ELF's sha256, which I recomputed. I ran fw-m4's bus_listing_check.py on the four myself: OK, 18 dsb checked in each, and the read's cycle order holds 7 times.
- **Flash:**

  | Image | Slot A | Slot B |
  |---|---|---|
  | release | 224556 | 224556 (85.7 %) |
  | measurement | 231820 | 231820 (88.4 %) |
  | emu-keys | 232852 | 232884 (88.8 %) |
  | emu-ddc0 | 233836 | 233836 (89.2 %) |
  | emu-keys-ddc0 | 242212 | 242244 (92.4 %, WARN) |

  boot.elf is 33936 bytes.

## Clean-room
Nothing new to scan. The source is cleared. Building an image set adds no hardware fact and no stock item.

## The restriction
- This set is for emu's reruns, including the T-A3-81 rerun with rf.log on, whose store-exact SEND lines decide check (d) and with it (a), (b), (f) and (g) of 27 Dec.
- It must not key a radio until that rerun shows A3.9a item 4's order and the gate has reviewed it.
