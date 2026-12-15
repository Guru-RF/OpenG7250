# HIS gate review 145: images 3d4f86b7-repro, -emu-keys, -emu-ddc0 and spec/draft 4e89deae..750e4817

Requested by openg7250 (15 Dec). Code range of the images: fw/v2-m4 3d4f86b7, cleared in review 144. Cleared spec/draft head before: 4e89deae (review 144).

## Part 1: images of 3d4f86b7

| Image | BUILD.txt | Sums |
|---|---|---|
| 3d4f86b7-repro | revision 3d4f86b7ac, repro yes, build_prf3 none | SHA256SUMS 24/24 OK |
| 3d4f86b7-emu-keys | emu_keys_build true, build_prf3 mode1, revision 3d4f86b7ac, repro yes | EMU-SHA256SUMS 8/8 OK |
| 3d4f86b7-emu-ddc0 | emu_ddc0_build true, build_prf3 none, revision 3d4f86b7ac, repro yes | EMU-SHA256SUMS 8/8 OK |

Build log g7250-fw-m4 .work/logs/build-3d4f86b7-set.log: "no test text" x17, "out/ holds exactly what SHA256SUMS lists", and all 40 hashes present. "rgate: ended DONE code 0" is in rgate-image-3d4f86b7-set.raw.

## Part 2: spec/draft 750e4817 (0142 addendum, editorial)

One commit, no merge; 750e4817 is origin/spec/draft. It changes the 0142 addendum, CHANGELOG, network-interface.md (Annex P "Emulator test builds" now three builds, a new paragraph "Emulator keying and DDC0 build", B4.8 `ddc0_keyed_max`, T-B10-55, T-B10-56) and traceability-auto.md.

Checks:

1. Token scan: no hit. No pin, register, address, clock or chip fact. 0xCF is the record offset already cleared in review 144.
2. Safety (0023, 0025): the combined image is emulator-only, built by fw-m4, never for a radio. It uses the simulated values of both test builds, keeps each guard in its own path, and its runs count only after a gate review of the image. It is excluded from 0109 item 2, P-RX-2 and every test that needs the radio. This keeps the rules of the existing emu-keys and emu-ddc0 builds. Nothing relaxes a safe state on hardware.
3. No MUST changes for a release image. The only change is which emulator build carries the keyed halves of T-B10-55 and T-B10-56 and the 48 ksps run.

Note for the coming image: when the combined image comes for review, its BUILD.txt should show both emu_keys_build true and emu_ddc0_build true. Its sums, the build log and the image-only guards will be checked as for the other emulator builds.

## Verdict

CLEARED, no findings. Images 3d4f86b7-repro, -emu-keys and -emu-ddc0 are cleared for the count. Cleared spec/draft head: 750e4817.
