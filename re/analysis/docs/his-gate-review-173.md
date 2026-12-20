# HIS gate review 173: image set 60ba7743

- Commit: 60ba7743baa3e65cc6961f9ceeec0d13e7414516 (fw/v2-m4). Its code was cleared in review 171.
- Sets: 60ba7743-repro, -emu-keys, -emu-ddc0 and -emu-keys-ddc0. They were made in one `build.sh --repro` with the three emulator-only images, on rustc 1.100.1.
- Verdict: **CLEARED. The images are cleared for the count.**

## Sums

- `shasum -a 256 -c` in the shared images folder and in fw-m4's copy gives:
  - repro: 24 of 24 OK in each copy;
  - emu-keys, emu-ddc0 and emu-keys-ddc0: 8 of 8 OK each, in each copy.
- SHA256SUMS and the three EMU-SHA256SUMS files are identical in both copies.
- All 29 hashes given are in the sums files and appear in both build-60ba7743-set.log and rgate-image-60ba7743-set.raw. Each hash names the file it was given for:
  - per emulator set: merged elf, app-a elf and bin, app-b elf and bin, BUILD.txt;
  - repro: g7250.elf, app-a and app-b elf and bin, boot.bin, first-install.bin, slot-a and slot-b .g7pk, BUILD.txt;
  - boot.elf.
- Only g7250-boot.elf (f4aa9752...) is shared between the emulator sets and repro. No other hash appears in more than one set.

## Logs (fw-m4's .work/logs)

build-60ba7743-set.log and rgate-image-60ba7743-set.raw each have:

- "no test text" ×18;
- "out/ holds exactly what SHA256SUMS lists" ×1;
- "is refused as a product image" ×6;
- "marked a test image and refused for a first install" ×3;
- warnings only on the embassy-stm32 max_value deprecation: 11 warnings, 22 warning lines, nothing else.

"rgate: ended DONE code 0" is in the .raw.

## BUILD.txt

- Every set has revision 60ba7743ba and toolchain rustc 1.100.1 and cargo 1.100.1.
- The markers per set are the same as for set 2a89969e (review 166):

| Set | Markers |
|---|---|
| repro | no emu marker; build_prf3 none |
| emu-keys | emu_keys_build true; build_prf3 mode1 |
| emu-ddc0 | emu_ddc0_build true; build_prf3 none |
| emu-keys-ddc0 | emu_keys_build and emu_ddc0_build true; ddc0_keyed_max 48; build_prf3 mode1 |

## Notes

- That boot.elf differs from earlier sets only by the commit id in its header is openg7250's statement. I did not compare it byte by byte. Its hash matches in every set and in the logs.
- No HIS content is touched. The images come from cleared code (review 171).
