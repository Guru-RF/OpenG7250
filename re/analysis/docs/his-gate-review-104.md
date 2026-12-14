# HIS gate review 104: fw/v2-m3 5f30c042..5e330be9, image 5f30c042-emu-keys

Date: 2026-12-14. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The cleared m3 head is 5f30c042 (review 103), so there is no gap. The range is one commit, 5e330be9,
with no merge, in 2 files (+36 -15). 5f30c042 is an ancestor of 5e330be9. On origin,
fw/v2-m3 = 5e330be9.

- In each pass of P2::tick, the DUC now takes the host's I&Q samples (consume_into) before the
  silence check, the start of t_blank and the sensor limits. A FIFO refill therefore counts in the
  same pass (A3.9a item 6).
- The code is moved, not changed.
- A forbidden.rs pin fixes the order: take, silence, t_blank's start, limits; one take per pass.
- Basis: ek26, the product image on the emulator, in T-A3-73. Fault 10 came 1.6 ms after a refill
  that ended an empty spell of about 8 ms.

## The image 5f30c042-emu-keys (checked 2026-12-14, answered without a gate commit)

- Build log: g7250-fw-m3 .work/logs/rgate-lit-img5f30c042.log.
- BUILD.txt: emu_keys_build true, build_prf3 mode1, revision 5f30c0422c, repro yes.
- `shasum -a 256 -c EMU-SHA256SUMS` passes all 8 entries, and every hash appears in the log.
- The log has 17 "no test text" lines, one "out/ holds exactly what SHA256SUMS lists", and ends
  with "rgate: ended DONE code 0".
- Result: OK. The revision is the m3 head cleared in review 103.

## Checks

- Token scan (r67/scan.py): no hits that matter. The only hit is "register" in the product's
  telemetry Registers struct.
- DUC I&Q, the FIFO and fault 10 ("RF while not keyed") are the product's own terms. No pin, chip
  register, stock sequence, timing or value, EEPROM calibration or crystal value appears.

## Verdict

CLEARED, no findings. The 5f30c042 emu-keys image is OK. The cleared m3 head is now 5e330be9. The
5e330be9 emu-keys image follows from openg7250 and will be recorded in the next review. Review 94
N1 stays open for the next 0139 touch.
