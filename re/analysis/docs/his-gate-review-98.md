# HIS gate review 98: tb/v1.1 c94c1bc4..d132bda1

Date: 2026-12-14. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The cleared tb head is c94c1bc4 (review 95), so there is no gap. The range has seven commits and no
merge. c94c1bc4 is an ancestor of d132bda1. The range touches 15 files (+830 -158). On origin,
tb/v1.1 = d132bda1.

- 6ba4f9b7: T-B9-01 unit tests only. The ek23 CWX window passes 0139's 100-gap mean.
- c6d3e8ae and 57a5ef9e import the spec:
  - c6d3e8ae imports 86825544 (0140), cleared in review 95;
  - 57a5ef9e imports 17aa837f, cleared in review 97.
  At d132bda1 all five product/spec files are identical to spec 17aa837f; I compared the blobs.
- c6d3e8ae: T-B9-05 is judged by 0140 items 1, 2 and 4.
  - The fast-register and snapshot sets come from the record's telemetry bits.
  - The registers are TLM_SWR 0x0306, TLM_PA_CURRENT 0x0304, TLM_SUPPLY_CURRENT 0x0305,
    TLM_PA_TEMP sensor 0 0x0300 and SENSOR_VALID 0x0307.
  - These are the product's own register map (B8, Table B8-2 group 3), not chip registers.
- 9a3613a9 and d0689fca: T-B6-21 is judged by 0140 items 3 and 4. Frames are timed at sequence
  0, drops under B11.7 are counted, and the 1028-byte packet length is still a judged check.
- 57a5ef9e and d132bda1: T-A1-30 is judged on the emulator with flash.log, net.log, hw.trace and
  hw.observe (StoreTiming). It checks that:
  - the first store program or erase comes no earlier than RF gone (the bias at 0), with the
    margins of review 94;
  - the SET_CONFIG reply (port 7251, command from the management header) comes no earlier than RF
    gone and no earlier than the store write starts;
  - no store write ends after the reply.
- 0aba6cf7: KeyMark times the first status packet from rf.log's key event alone.

## Checks

- Token scan (r67/scan.py), outside the identical spec import:
  - the product's register-map addresses, as above;
  - "the bias at 0" (HIS 85, no channel value);
  - "the image's latch of the key", rf.log's key event, a product-level term.
- Watch item from review 95: T-A1-30 reads only flash.log's op, t_us, t_last_us and t_end_us.
  - tb already used op, t_us and t_end_us (t_flash.py; testlist-format.md).
  - t_last_us is documented in re/emu FLASH-model.md at emu/bench dcdf0d8b.
  - These are bench timing fields. same_data, unidentified and overwrite are not read, so the
    watch item stays as it is.
- The ek23 figures are the product image's own on the emulator: rf 1 about 20 ms after the key,
  and the bias at 0 2.1 ms after RF gone.
- No pin, chip register, ADC channel, stock sequence, timing or value, EEPROM calibration or
  crystal value appears.

## Verdict

CLEARED, no findings. The cleared tb head is now d132bda1. Review 94 N1 stays open for the next
0139 touch. The watch item from review 95 still applies to same_data, unidentified and overwrite.
