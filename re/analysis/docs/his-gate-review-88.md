# HIS gate review 88: fw/v2-m3 4b665f6e..6bac8dcc

Date: 2026-12-13. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The cleared m3 head is 4b665f6e (review 86), so there is no gap. `git log 6bac8dcc ^4b665f6e
^1aa884f7` gives two commits, with no merge. On origin, fw/v2-m3 = 6bac8dcc. The diff touches 6 files
(+116 -7).

- 4339a582 keypath: a PTT key with DUC I&Q and no non-zero sample yet calls limits.rf_ended at the
  key. "RF while not keyed" then runs from t_blank after the key (A3.9a item 6). A test in
  keypath/tests/radio.rs covers it, with a threshold of 100 mW and t_blank 20 ms as test values.
- 6bac8dcc:
  - p2.rs: the status packet moves into status_pass; status_keyed sends it while keyed with an
    owner.
  - net.rs: the net task calls status_keyed before every entry of session::P2_PASS.
  - forbidden.rs: its pins move with the code.
  - telemetry.rs: a timing rig over P2_PASS, with an assumed 0.75 ms per RX_BUF of SPI bytes, holds
    the mean gap at 1 ms.

## Checks

- Token scan (r67/scan.py): one hit, "status registers", which means the product's B8 registers.
- Both commits are product logic for spec rules: A3.9a item 6, B9.4 and B8.2. The SPI cost in the
  rig is a test assumption taken from the emulator's run. It is not a chip fact, and the product's
  SPI clock is its own choice. No pin, chip register, stock-firmware behaviour, EEPROM calibration
  or crystal value appears.

## Verdict

CLEARED, no findings. The cleared m3 head is now 6bac8dcc. The 6bac8dcc emu-keys image is not
reviewed here. It gets the image check of review 84 when its build log is reported.
