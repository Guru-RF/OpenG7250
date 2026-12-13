# HIS gate review 83: tb/v1.1 d18fde5b..ca344da8 and fw/v2-m1 37c15733..d635ac4a

Date: 2026-12-13. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

Both ranges start at the last cleared heads (tb d18fde5b, review 82; m1 37c15733, review 78), so
there is no gap. Neither has a merge. On origin: tb/v1.1 = ca344da8, fw/v2-m1 = d635ac4a.

tb (5 files, +210 -23):

- 1785f648: keyed_with_rf keeps the owner's session alive (t_a2.KeptAlive, High Priority with PTT 1
  every 100 ms) until the commanded reset is sent. Applies to T-A1-36, -41, -49 and -51.
- ea661260: post_keyed mutes the owner's host (Host.mute). The quiet DUC I&Q feed to radio port 1029
  ends at the reset's send, and no PTT 0 is sent.
- ca344da8: T-B9-01 gets a second keyed window, class CW keyed by CWX (High Priority byte 5 bits [0]
  and [1], break-in, a straight key held 0.3 s, under B10.5a's 1 s cap). No DUC I&Q is sent.

fw/v2-m1 (2 files, +36):

- d635ac4a: build.sh writes a `build_prf3` line into each image folder's BUILD.txt: "mode1" in the
  emu-keys folder, "none" in the release, emu-ddc0 and measurement folders. A host test in calset.rs
  holds the lines to values::BUILD_P_RF_3:
  - under cfg(emu-keys) the value is mode 1, P_rf_off 0, t_rf_off 30 000 us;
  - otherwise it is None.

## Checks

- Token scan (r67/scan.py) of both diffs: no hits.
- Port 1029, the High Priority byte 5 CWX bits, break-in and the B10.5a cap all come from the
  product's protocol (openHPSDR Protocol 2 layout as spec B9, B10). None is board wiring.
- d635ac4a's mode 1, 30 ms is the emu-keys build's simulated value
  (calset.rs values::simulated::P_RF_3, cfg(feature emu-keys)), cleared with m3 736638d5 and
  m1 37c15733. The word "board" names the Annex P class of the parameter. The release line "none"
  agrees with BUILD_P_RF_3 = None (Annex P pending). There is no HIS or stock value.
- No pins, chip registers, stock-firmware behaviour, EEPROM calibration or crystal values.

## Erratum to review 82

Review 82 said P-RF-3 mode 1, t_rf_off 30 ms is "tb's simulated set (encodings.py)". That source is
wrong: encodings.py's value is the reference model's own. The value tb relies on is fw's emu-keys
build value: calset.rs `values::BUILD_P_RF_3 = Some(&simulated::P_RF_3)` only under
cfg(feature emu-keys), None otherwise, in m3 736638d5 and m1 37c15733. Both are cleared. It is a
simulated build value, not a HIS or board fact. Review 82's verdict does not change, because tb
reads mode 1 from the endpoint or params and assumes nothing.

## Verdict

CLEARED, no findings.

Cleared heads: tb ca344da8, m1 d635ac4a.
