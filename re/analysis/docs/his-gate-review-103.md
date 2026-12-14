# HIS gate review 103: fw/v2-m3 7b0495ca..5f30c042

Date: 2026-12-14. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The cleared m3 head is 7b0495ca (review 100), so there is no gap. The range is one commit, 5f30c042,
with no merge, in 3 files (+47 -6). 7b0495ca is an ancestor of 5f30c042. On origin,
fw/v2-m3 = 5f30c042.

- "While transmitting" for B9.4's status rate now counts from the key: P2::transmitting is
  was_keyed or KeyPath::keyed_or_keying. keyed_or_keying is true while keyed, while the relays
  settle for a key (A3.9a item 3), or while the key sequence runs (A3.9a item 4).
- With this, the first keyed status packet comes within 2 ms of the key (0139 point 3).
- Basis: ek26, the product image on the emulator, sent no status packet for 16.7 ms of the key
  sequence.
- A keypath unit test covers this, and the forbidden.rs pins follow.

## Checks

- Token scan (r67/scan.py): no hits.
- The relay settle and the key sequence are named only as the product's A3.9a items. No relay,
  pin, timing value or register is stated.
- No chip register, stock sequence, timing or value, EEPROM calibration or crystal value appears.

## Verdict

CLEARED, no findings. The cleared m3 head is now 5f30c042. The 5f30c042 emu-keys image follows from
openg7250 and will be recorded in the next review. Review 94 N1 stays open for the next 0139 touch.
