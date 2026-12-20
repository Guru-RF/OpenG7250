# HIS gate review 179: image set 655ceb75

- Commit: 655ceb75d048a6b0e88803311021fff1c18ff181 (fw/v2-m4). Its code was cleared in review 178.
- Sets: 655ceb75-repro, -emu-keys, -emu-ddc0 and -emu-keys-ddc0.
- Build: one `build.sh --repro` with the three emulator-only images, on rustc 1.100.1, built by name.
- Verdict: **CLEARED. The images are cleared for the count.**

## Route

rgate-image-655ceb75-set.raw has "rgate-job: og7250 at 655ceb75" and "==COMMIT== 655ceb75d048a6b0e88803311021fff1c18ff181". This is the by-name path. No failed attempt is logged.

## Sums

- `shasum -a 256 -c` in the shared images folder and in fw-m4's copy gives:
  - repro: 26 of 26 OK in each copy, the switch-back pair in test/ included;
  - emu-keys, emu-ddc0 and emu-keys-ddc0: 8 of 8 OK each, in each copy.
- SHA256SUMS and the three EMU-SHA256SUMS files are identical in both copies.
- All 31 hashes given are in the sums files and appear in both build-655ceb75-set.log and rgate-image-655ceb75-set.raw. Each names the file it was given for.
- Only g7250-boot.elf (f7e6405a...) is shared between the emulator sets and repro.

## Logs (fw-m4's .work/logs)

Both logs have:

- "no test text" ×18;
- "out/ holds exactly what SHA256SUMS lists" ×1;
- "is refused as a product image" ×6;
- "marked a test image and refused for a first install" ×3;
- warnings only on the embassy-stm32 max_value deprecation: 12 warnings, 24 warning lines, nothing else. This is as for set e69e873d, with the switch-back build.

"rgate: ended DONE code 0" is in the .raw.

## BUILD.txt

- Every set has revision 655ceb75d0 and toolchain rustc 1.100.1 and cargo 1.100.1.
- The markers are the same as for sets e69e873d and 60ba7743:

| Set | Markers |
|---|---|
| repro | no emu marker; build_prf3 none |
| emu-keys | emu_keys_build true; build_prf3 mode1 |
| emu-ddc0 | emu_ddc0_build true; build_prf3 none |
| emu-keys-ddc0 | emu_keys_build and emu_ddc0_build true; ddc0_keyed_max 48; build_prf3 mode1 |

No HIS content is touched.
