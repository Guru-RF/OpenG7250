# HIS gate review 175: image set e69e873d

- Commit: e69e873d71cdadac256fd50ab669a791c82a4258 (fw/v2-m4). Its code was cleared in review 174.
- Sets: e69e873d-repro, -emu-keys, -emu-ddc0 and -emu-keys-ddc0. They were made in one `build.sh --repro` with the three emulator-only images, on rustc 1.100.1.
- Verdict: **CLEARED. The images are cleared for the emulator count.**
  - F1 of review 174 was a docs matter and is now closed (174 addendum). The images do not depend on it.
  - The docs-only change e73170ed does not change the images.

## Route

- rgate's by-name path failed on m5: rgate-byname-fail-image-e69e873d.raw and -fullid.raw, and rgate-image-e69e873d71cdadac…-set.raw. Each is a 1043-byte log reading "ended FAILED code 129 (job) after 1s", with no build.
- The build that counts ran from a git bundle: rgate-image-e69e873d-set.raw. It has "rgate-job: og7250 at e69e873d", "==COMMIT== e69e873d71cdadac256fd50ab669a791c82a4258" and "rgate: ended DONE code 0 (job) after 5m".
- The commit id is the same, and --repro uses the fixed build path, so the route does not change the sums.

## Sums

- `shasum -a 256 -c` in the shared images folder and in fw-m4's copy gives:
  - repro: 26 of 26 OK in each copy. The two new files are test/g7250-app-a-duc-blocking.elf and test/g7250-duc-blocking.elf, the switch-back build of review 174's C1.
  - emu-keys, emu-ddc0 and emu-keys-ddc0: 8 of 8 OK each, in each copy.
- SHA256SUMS and the three EMU-SHA256SUMS files are identical in both copies.
- All 31 hashes given are in the sums files and appear in both build-e69e873d-set.log and rgate-image-e69e873d-set.raw. Each names the file it was given for, the two switch-back files included.
- Only g7250-boot.elf (5ca97241...) is shared between the emulator sets and repro.

## Logs (fw-m4's .work/logs)

build-e69e873d-set.log and rgate-image-e69e873d-set.raw each have:

- "no test text" ×18;
- "out/ holds exactly what SHA256SUMS lists" ×1;
- "is refused as a product image" ×6;
- "marked a test image and refused for a first install" ×3;
- warnings only on the embassy-stm32 max_value deprecation, now 12 warnings and 24 warning lines. The extra one is from the switch-back build, which compiles embassy once more, as openg7250 said. There are no other warnings.

"rgate: ended DONE code 0" is in the .raw. The refusal counts are unchanged from set 60ba7743.

## BUILD.txt

- Every set has revision e69e873d71 and toolchain rustc 1.100.1 and cargo 1.100.1.
- The markers are the same as for sets 60ba7743 and 2a89969e:

| Set | Markers |
|---|---|
| repro | no emu marker; build_prf3 none |
| emu-keys | emu_keys_build true; build_prf3 mode1 |
| emu-ddc0 | emu_ddc0_build true; build_prf3 none |
| emu-keys-ddc0 | emu_keys_build and emu_ddc0_build true; ddc0_keyed_max 48; build_prf3 mode1 |

## Notes

- The switch-back files are in out/test, as review 174 expected.
- No HIS content is touched.
