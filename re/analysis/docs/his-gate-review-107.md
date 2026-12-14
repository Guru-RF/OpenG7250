# HIS gate review 107: fw/v2-m3 8f4521c3..40dc3769, image 40dc3769-emu-keys

Date: 2026-12-14. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The cleared m3 head is 8f4521c3 (review 105), so there is no gap. The range is one commit, 40dc3769,
with no merge, in 3 files (+26 -1). 8f4521c3 is an ancestor of 40dc3769. On origin,
fw/v2-m3 = 40dc3769.

- The fast-register push clock now takes P2::transmitting() (review 103), not the keyed state
  alone. The first fast push therefore comes at the key (0140 point 3, T-B9-05).
- Basis: ek27, the product image on the emulator, measured 20.418 ms after the key.
- A telemetry.rs host test checks this, with a keyed-only control. A forbidden.rs pin follows.
- The test's 20 ms key sequence is a synthetic test value that echoes the emulator figure. It is
  not a board timing stated as fact.

## The image 40dc3769-emu-keys

- Build log: g7250-fw-m3 .work/logs/rgate-lit-img40dc3769.log.
- BUILD.txt: emu_keys_build true, build_prf3 mode1, revision 40dc3769ce, repro yes.
- `shasum -a 256 -c EMU-SHA256SUMS` passes all 8 entries, and every hash appears in the log.
- The log has 17 "no test text" lines, one "out/ holds exactly what SHA256SUMS lists", and ends
  with "rgate: ended DONE code 0".
- Result: OK. The revision is the m3 head cleared here.

## Checks

- Token scan (r67/scan.py): one hit, "fast-register", which is the product's register-map term.
- No pin, chip register, stock sequence, timing or value, EEPROM calibration or crystal value
  appears.

## Verdict

CLEARED, no findings. The 40dc3769 emu-keys image is OK. The cleared m3 head is now 40dc3769.
Review 94 N1 stays open for the next 0139 touch.
