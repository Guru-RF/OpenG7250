# HIS gate review 89: fw/v2-m3 6bac8dcc..2314227a, and the image 6bac8dcc-emu-keys

Date: 2026-12-13. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The cleared m3 head is 6bac8dcc (review 88), so there is no gap. The range is one commit, 2314227a,
with no merge. On origin, fw/v2-m3 = 2314227a. It changes 4 files (+124 -4) and answers fw-m2's T1,
T2 and R1 on 4b665f6e..6bac8dcc.

- T1 (keypath.rs): try_key sets cwx_ready before keyer_feeds is asked. Before this, a PTT key fed by
  the CW keyer was given the t_blank of 4339a582, because keyer_feeds read the previous
  transmission's flag. A new test in keypath/tests/radio.rs: with CW and break-in clear, a
  keyer-fed PTT is not blanked (A3.9a item 6).
- T2 (tests/stop_bound.rs): the rig gets a keyed mode with status_keyed. A new test checks that
  after a stop, a watchdog end or a link loss no mid-pass status packet goes after the end, within
  0132's bound.
- R1 (telemetry.rs): a comment lists what the timing rig leaves out.

## Checks

- Token scan (r67/scan.py): hits only on "register" in comments, meaning the product's register
  packet and entries.
- Product logic and tests for spec rules: A3.9a item 6, B9.4 and 0132. The test values (100 mW,
  t_blank 20 ms) belong to the tests. No pin, chip register, stock-firmware behaviour, EEPROM
  calibration or crystal value appears.

## Image 6bac8dcc-emu-keys (gate check of 13 Dec, recorded here)

- Build log: g7250-fw-m3 .work/logs/rgate-lit-img6bac8dcc.log, ended DONE 0.
- BUILD.txt: emu_keys_build true, build_prf3 mode1, revision 6bac8dccf0, repro yes.
- Checksums: all 8 EMU-SHA256SUMS entries verify against the files in the image folder, and each
  hash also appears in the build log.
- No test text in the loaded bytes of the out/ images.

The image is cleared together with m3 6bac8dcc (review 88).

## Verdict

CLEARED, no findings. The cleared m3 head is now 2314227a. The 2314227a emu-keys image is not
reviewed here. It gets the same check when its build log is reported.
