# HIS gate review 150: image set 5b5af363 (repro, emu-keys, emu-ddc0, emu-keys-ddc0)

Requested by openg7250 (15 Dec). Code: fw/v2-m4 5b5af363, cleared in review 149. One build of four images. This is the first emu-keys-ddc0 image (0142 Annex P addendum, spec ad70470b).

## Images

| Image | BUILD.txt (inside; the sibling note is present too) | Sums |
|---|---|---|
| 5b5af363-repro | revision 5b5af36332, repro yes, build_prf3 none | SHA256SUMS 24/24 OK |
| 5b5af363-emu-keys | emu_keys_build true, build_prf3 mode1, revision 5b5af36332, repro yes | EMU-SHA256SUMS 8/8 OK |
| 5b5af363-emu-ddc0 | emu_ddc0_build true, build_prf3 none, revision 5b5af36332, repro yes | EMU-SHA256SUMS 8/8 OK |
| 5b5af363-emu-keys-ddc0 | emu_keys_build true, emu_ddc0_build true, ddc0_keyed_max 48, build_prf3 mode1, revision 5b5af36332, repro yes | EMU-SHA256SUMS 8/8 OK |

The combined image meets the note of review 145: both emu markers are true, with build_prf3 mode1 and ddc0_keyed_max 48 as spec ad70470b allows for that build alone.

## Build log

g7250-fw-m4 .work/logs/build-5b5af363-set.log:
- All 48 hashes are present.
- "out/ holds exactly what SHA256SUMS lists" is present.
- "no test text" appears 18 times, against 17 before. The extra line is one more check of out/g7250-app-a.elf, the `check-no-test-text.py ... --expect` step that build.sh added in 5b5af363 for the combined build (review 149). It is expected.
- "is refused as a product image" appears 6 times, two slots for each of the three emulator builds.
- "emulator keying and DDC0: its image is marked a test image and refused for a first install, as expected" is present.
- "rgate: ended DONE code 0" is in rgate-image-5b5af363-set.raw.

Of the three emulator images, the only file in the release's SHA256SUMS is g7250-boot.elf. That is the release's boot stage, shared by design as in earlier sets. No emulator app image is in out/.

## Safety

The images are built from the code cleared in review 149. On a radio the combined image's bus permit and key path are both closed by the identity read (HIS 10), and its test-image mark is refused by the boot stage, the update path and the first-install tool. These images are emulator-only evidence, under Annex P.

## Verdict

CLEARED, no findings. Images 5b5af363-repro, -emu-keys, -emu-ddc0 and -emu-keys-ddc0 are cleared for the count. The last is cleared for the runs Annex P names (the 48 ksps run for ddc0_keyed_max, the keyed halves of T-B10-55 and T-B10-56).
