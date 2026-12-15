# HIS gate review 127: fw/v2-m3 7fe8bdb4..685de7c1

Date: 2026-12-15. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The range starts at the cleared head m3 7fe8bdb4 (review 124), so there is no gap. It is one commit
with no merge, by on8st, and the start is an ancestor of the end. On origin, fw/v2-m3 = 685de7c1.

### m3 685de7c1 (emu_keys.rs board and safety, main.rs, forbidden.rs; +128 -3)

This implements spec c8e72a5e (review 125) in the emu-keys build only.

- **The word.** ELEMENT_ADDR = 0x5802_4BF4, PWR block offset 0x3F4, below the RF-off word (0x3F8)
  and the identity word (0x3FC). element_word packs bit 31 (start 1, end 0), bits 30..24 (the
  element number mod 128) and bits 23..0 (µs uptime mod 2^24).
- **Where it is stored.** In Keyer::cw_element, called from KeyPath::run_keyer, where the keyer
  decides the element. An element cut short ends in BoardRf::unkey, before RF off. Both calls are
  under `#[cfg(feature = "emu-keys")]`.
- **The guard.** Each store comes only after a read of IDENTITY_ADDR gives the emulator's identity
  (may_key). It is the build's only write_volatile, pinned by forbidden.rs, which also checks that
  net.rs, p2.rs, pa_dac.rs and rx.rs do not name ELEMENT_ADDR. Nothing goes to the DUC.

## openg7250's question: does the address appear only in the build code?

Yes. Neither origin/tb/v1.1 nor origin/spec/draft contains 58024bf4, 5802_4bf4 or 0x3f4; both
greps return 0 lines. The spec (c8e72a5e) speaks only of "an emulator-only observation word". The
address is in the fw build code: product/firmware's safety emu_keys.rs and board emu_keys.rs. The
emulator side will need the same address in re/emu, which is the RE side.

## Against the HIS and safety (0023, 0025, 0129)

- HIS 10 (VERIFIED rule, RM0468 Table 7 note 1): an access to undefined space inside a
  peripheral's block returns zeros with no bus error. PWR registers end at offset 0x028, so 0x3F4
  lies in undefined space, as 0x3F8 and 0x3FC do.
- HIS 10 names a *read* at 0x3F8 and 0x3FC. It says nothing about writes, and nothing about 0x3F4
  by name. That is acceptable here because the store is never made on a radio: there the identity
  read at 0x3FC gives 0 (HIS 10), so may_key fails and nothing is stored. This is the same pattern
  as the RF-off word cleared in review 33.
- Observation, not a finding: if a later build ever writes to this space without the identity
  guard, HIS 10 would first need a statement about writes. Today no such path exists, and
  forbidden.rs pins the one store.
- The word carries the firmware's own element timing (B10.5a and b). That is product behaviour, not
  stock.

## Checks

- Token scan (r67/scan.py) hits:
  - the address and bit masks in the build code, discussed above;
  - "HIS 10" in a safety comment.
- No pin, register map, stock sequence, timing or value, EEPROM calibration or crystal value
  reaches tb or spec.
- Full line g7250-fw-m3 .work/logs/rgate-lit-full685de7c1.log names 685de7c1. It shows 230 "test
  result: ok" lines, 0 FAILED and DONE code 0.

## Verdict

CLEARED, no findings. The cleared head is now fw/v2-m3 685de7c1. No findings are open. The watch
item from review 125 stands for tb: tb reads the word through a bench-interface name, never by
address.
