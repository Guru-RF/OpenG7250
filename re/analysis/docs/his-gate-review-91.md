# HIS gate review 91: fw/v2-m3 b95e09d2..4eda4238, and the image b95e09d2-emu-keys

Date: 2026-12-13. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The cleared m3 head is b95e09d2 (review 90), so there is no gap. The range is one commit, 4eda4238,
with no merge. On origin, fw/v2-m3 = 4eda4238.

4eda4238 changes one file, crates/store/src/lib.rs (+8 -4). The change is wording only. The store
map's begin line and its doc comments now say that the begin record holds the commit record's
address (commit_address), and that the commit word is HEADER (16) bytes on (0104). Its test checks
the new line and the absence of the old one.

## Checks

- Token scan (r67/scan.py): no hits.
- The store layout is the product's own (0104, its flash store in sectors 6 and 7). No chip fact,
  stock-firmware format, EEPROM calibration or crystal value appears. No code behaviour changes.

## Image b95e09d2-emu-keys (gate check of 13 Dec, recorded here)

- Build log: g7250-fw-m3 .work/logs/rgate-lit-imgb95e09d2.log, ended DONE 0.
- BUILD.txt: emu_keys_build true, build_prf3 mode1, revision b95e09d2e4, repro yes.
- Checksums: all 8 EMU-SHA256SUMS entries verify against the files, and each hash also appears in
  the build log.
- No test text in the loaded bytes of the out/ images.

The image is cleared together with m3 b95e09d2 (review 90).

## Verdict

CLEARED, no findings. The cleared m3 head is now 4eda4238.
