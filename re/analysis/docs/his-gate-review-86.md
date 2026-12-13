# HIS gate review 86: fw/v2-m3 736638d5..4b665f6e, and the image 1aa884f7-emu-keys

Date: 2026-12-13. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

fw/v2-m3 moves from 736638d5 (review 69) to 4b665f6e by fast-forward. It has no merge, and 736638d5
and 1aa884f7 (m1, review 85) are both ancestors. `git log 4b665f6e ^1aa884f7 ^736638d5` gives one
commit, 4b665f6e, so there is no gap. On origin, fw/v2-m3 = 4b665f6e.

4b665f6e adds 78 lines, all of them test-only: the module regmap::tests::sweep_older in regmap.rs.
It kills three survivors of the a7fec969 mutation sweep in older code:

- regmap.rs:561: an accepted ATU_TUNE start answers ATU_TUNE in force alone (B8.4). Only the no-op
  answer carries ATU_STATE (A3.9b).
- regmap.rs:591: the arm confirmation is t_ref of the 10 ms edge rule (B11.6a; 0022). A repeated
  arm is a no-op that sets no new t_ref (B10.2).
- regmap.rs:623: FAULT_CLEAR's gone mask names class 1 codes only. Class 2 stays latched until
  reset (A3.5; Table B8-3).

## Checks

- Token scan (r67/scan.py): three hits on "latch" and "board". They mean the product's fault latch
  and a test board that keys when asked (KeysRf). None is hardware.
- All values are spec rules: the 10 ms edge, the fault classes and the register names of the
  product map (B8). There is no pin, chip register, stock-firmware behaviour, EEPROM calibration or
  crystal value.

## Image 1aa884f7-emu-keys (gate check of 13 Dec, recorded here)

- Build log: g7250-fw-m3 .work/logs/rgate-lit-img1aa884f7.log, ended DONE 0.
- BUILD.txt: emu_keys_build true, build_prf3 mode1, revision 1aa884f7da, repro yes.
- Checksums: all 8 EMU-SHA256SUMS entries verify against the files in the image folder, and each
  hash also appears in the build log.
- No test text in the loaded bytes of the out/ images.

The image is cleared together with m1 1aa884f7 (review 85).

## Verdict

CLEARED, no findings. The cleared m3 head is now 4b665f6e.
