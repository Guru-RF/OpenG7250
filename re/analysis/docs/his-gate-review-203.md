# HIS gate review 203: image set f7a89436

Requested by openg7250, 2026-12-20. The commit is f7a89436, the cleared fw head (review 202), on
fw/v2-m1 and fw/v2-m4. It was built by name in one rgate job: --repro with the three
emulator-only images, exit 0. Cleared HIS base: his/next 4333c01a.

I checked it with the review 200 script, setting this id and the 17 hashes from the request
(.work/clean-room/r203/imgcheck.py).

## Sums

- shasum -c in the shared copy and in fw-m4's copy:
  - repro: 26 of 26, with the switch-back pair in test/;
  - emu-keys, emu-ddc0 and emu-keys-ddc0: 8 of 8 each.
- The sums files are identical in both copies.
- All 17 given hashes appear in the sums, in build-f7a89436-set.log and in
  rgate-image-f7a89436-set.raw.

## Logs

The build log and the .raw each show:
- "no test text" x18;
- "out/ holds exactly what SHA256SUMS lists" x1;
- "is refused as a product image" x6;
- "marked a test image and refused for a first install" x3;
- 24 warning lines, the known 12 max_value warnings;
- check-ramfunc: 24 lines, all "no branch out of RAM".

The .raw also has "rgate: ended DONE code 0" and ==COMMIT== f7a89436038d6c7145cb30be0fe8ff96f8bff9fa.

## BUILD.txt

Every set shows revision f7a8943603. The markers:

| Set | Markers |
|---|---|
| repro | build_prf3 none |
| emu-keys | emu_keys_build true, build_prf3 mode1 |
| emu-ddc0 | emu_ddc0_build true, build_prf3 none |
| emu-keys-ddc0 | both emulator markers, ddc0_keyed_max 48 (acting only with the emulator's identity present), build_prf3 mode1 |

The only file whose hash is shared between sets is g7250-boot.elf.

## check-dtcm and size

- check-dtcm: "p2::DUC in DTCM" x8 and "rx::RING in DTCM" x8, no FAIL. The DTCM address in that
  line is the chip's public memory map.
- size.txt, slot A:

  | Set | Slot A | Warning |
  |---|---|---|
  | repro | 228276 (87.1 %) | as the request |
  | emu-keys | 235748 (89.9 %) | |
  | emu-ddc0 | 237252 (90.5 %) | the size script's WARN |
  | emu-keys-ddc0 | 244660 (93.3 %) | the size script's WARN |

  Both WARNs are on emulator-only images, as at dd75b1e3.
- AXI RAM is 58.0 to 58.2 % in all four sets.
- The boot image is unchanged.

## Verdict

CLEARED, no findings. The image set f7a89436 is cleared. The count runs on it, carrying:
- review 193 O1;
- review 194 O1 and O2, with O2 read with the load line of about 1485 bytes (review 202 O1);
- review 201 O2;
- review 202 O2.
