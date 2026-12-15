# HIS gate review 156: image set 1c2f46b2 (repro, emu-keys, emu-ddc0, emu-keys-ddc0)

Requested by openg7250 (15 Dec). Code: fw/v2-m3 1c2f46b2, cleared in review 155 (fw/v2-m1 is at the same commit). One build, rgate job mxov0lyl-m5cmini-8766 at 1c2f46b2 ("rgate-job: og7250 at 1c2f46b2", "== revision 1c2f46b224").

## Images

| Image | BUILD.txt (inside; the sibling note is present too) | Sums |
|---|---|---|
| 1c2f46b2-repro | revision 1c2f46b224, repro yes, build_prf3 none | SHA256SUMS 24/24 OK |
| 1c2f46b2-emu-keys | emu_keys_build true, build_prf3 mode1, revision 1c2f46b224, repro yes | EMU-SHA256SUMS 8/8 OK |
| 1c2f46b2-emu-ddc0 | emu_ddc0_build true, build_prf3 none, revision 1c2f46b224, repro yes | EMU-SHA256SUMS 8/8 OK |
| 1c2f46b2-emu-keys-ddc0 | emu_keys_build true, emu_ddc0_build true, ddc0_keyed_max 48, build_prf3 mode1, revision 1c2f46b224, repro yes | EMU-SHA256SUMS 8/8 OK |

## Build log

g7250-fw-m3 .work/logs/rgate-lit-img1c2f46b2.log:
- All 48 hashes are present.
- "no test text" appears 18 times, the count since the combined build (review 150).
- "out/ holds exactly what SHA256SUMS lists" is present.
- "is refused as a product image" appears 6 times.
- The combined image's line "marked a test image and refused for a first install" is present.
- "rgate: ended DONE code 0" is present.

Of the three emulator images, the only file in the release's SHA256SUMS is g7250-boot.elf, shared by design.

## Safety

The images are built from the code cleared in reviews 149 and 155. The emulator images are emulator-only evidence under Annex P. On a radio they stay closed by the identity read (HIS 10) and are refused by their test-image mark.

## Verdict

CLEARED, no findings. Images 1c2f46b2-repro, -emu-keys, -emu-ddc0 and -emu-keys-ddc0 are cleared for the count. The combined image is cleared for the runs Annex P names.
