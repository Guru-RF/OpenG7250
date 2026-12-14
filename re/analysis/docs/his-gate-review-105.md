# HIS gate review 105: fw/v2-m3 5e330be9..8f4521c3, image 5e330be9-emu-keys

Date: 2026-12-14. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The cleared m3 head is 5e330be9 (review 104), so there is no gap. The range is one commit, 8f4521c3,
with no merge, in 3 files (+25 -3). 5e330be9 is an ancestor of 8f4521c3. On origin,
fw/v2-m3 = 8f4521c3. There is no board code change.

- C1: p2.rs changes only a comment, and the matching forbidden.rs pin message follows. The DUC
  take may come before track_key sees a keyed edge, and the window still starts at key_ms (K1).
- R1: a new keypath radio test. A PTT released while the relays settle (A3.9a item 3) still counts
  as keying until the settle ends. At the settle nothing keys, and the rate goes back to 50 ms.
  The test uses the existing test helpers (relays(), word()); no helper changes.

## The image 5e330be9-emu-keys (checked 2026-12-14, answered without a gate commit)

- Build log: g7250-fw-m3 .work/logs/rgate-lit-img5e330be9.log.
- BUILD.txt: emu_keys_build true, build_prf3 mode1, revision 5e330be9bf, repro yes.
- `shasum -a 256 -c EMU-SHA256SUMS` passes all 8 entries, and every hash appears in the log.
- The log has 17 "no test text" lines, one "out/ holds exactly what SHA256SUMS lists", and ends
  with "rgate: ended DONE code 0".
- Result: OK. The revision is the m3 head cleared in review 104.

## Checks

- Token scan (r67/scan.py): no hits.
- The relay settle is named only as the product's A3.9a item. No relay, pin, timing value from
  the board or register is stated.
- No chip register, stock sequence, timing or value, EEPROM calibration or crystal value appears.

## Verdict

CLEARED, no findings. The 5e330be9 emu-keys image is OK. The cleared m3 head is now 8f4521c3.
Review 94 N1 stays open for the next 0139 touch.
