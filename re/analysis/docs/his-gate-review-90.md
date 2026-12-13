# HIS gate review 90: fw/v2-m3 2314227a..b95e09d2, and the image 2314227a-emu-keys

Date: 2026-12-13. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The cleared m3 head is 2314227a (review 89), so there is no gap. The range is one commit, b95e09d2,
with no merge. On origin, fw/v2-m3 = b95e09d2. It changes 4 files (+115 -16).

b95e09d2 makes every address change (Table A3-1 event 9; A1.11a; T-A1-35) wait for RF gone:

- net.rs: address_change ends the session first, through p2.address_changed. It then keeps the old
  address until RF is gone or t_reset_wait has passed, running p2.rf_off_pass every ms. Five callers
  go through it: Set IP, SET_CONFIG, the DHCP lease, DECLINE and the previous configuration, plus
  relink. dhcp_step now only hands a new lease to its caller.
- p2.rs: rf_off_pass runs the key path's tick, its relay poll and limits_step, and sends nothing.
- mgmt.rs: address_change_proceeds is reset_wait != Wait. Its host test uses the times of emu's
  T-A1-35 run (30 ms, 60 ms) and T_RESET_WAIT_MS.
- forbidden.rs: pins the session end, the wait, the callers and the fact that the pass sends
  nothing.

## Checks

- Token scan (r67/scan.py): two hits on "bias", in comments that quote emu's hw.trace result. The
  bias channels are cleared HIS 85 and already in tb. No new pin or register appears.
- This is product logic for spec rules: A1.11a, A3.9a items 1 and 1a, and Table A3-1. chip.set_ip
  and BoardRf are existing product interfaces. The 30 ms is the emu-keys simulated t_rf_off
  (reviews 82 and 83). No stock-firmware behaviour, EEPROM calibration or crystal value appears.

## Image 2314227a-emu-keys (gate check of 13 Dec, recorded here)

- Build log: g7250-fw-m3 .work/logs/rgate-lit-img2314227a.log, ended DONE 0.
- BUILD.txt: emu_keys_build true, build_prf3 mode1, revision 2314227a7f, repro yes.
- Checksums: all 8 EMU-SHA256SUMS entries verify against the files, and each hash also appears in
  the build log.
- No test text in the loaded bytes of the out/ images.

The image is cleared together with m3 2314227a (review 89).

## Verdict

CLEARED, no findings. The cleared m3 head is now b95e09d2. The b95e09d2 emu-keys image is not
reviewed here. It gets the same check when its build log is reported.
