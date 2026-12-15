# HIS gate review 121: tb/v1.1 61c685c2..647625b8

Date: 2026-12-15. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The range starts at the cleared head tb 61c685c2 (review 120), so there is no gap. It is one commit
with no merge, by on8st, and the start is an ancestor of the end. On origin, tb/v1.1 = 647625b8.
The commit touches 9 files, +270 -52.

## What changes (647625b8, the ek32 bench rows)

- **T-B10-50.** It measures the time from the last High Priority packet to SEND released. The
  packet's time is now its radio-time arrival in net.log (to_radio, port 1027). Where net.log has
  none, key.log is used as before (release_after_last_hp).
- **T-B10-52.** The set (tx_path) is written once, on a host of its own, before the cases.
- **T-B5-13, -17 and -24.** Where the build offers no DDC0 (record streams bit 0, B4.8), the DDC0
  halves are parts naming EMU_DDC0. The emu-ddc0 build judges them.
- **T-B5-13's receive state on 7.1 MHz.** This is a part, "waits for P-RF-1", except on the
  reference model where P-RF-1 is held. This follows spec 3354b2c4 (review 119).
- **T-B5-16.** Catalogue timeout 300 s, from the existing 40 s reachability budget.
- **T-B6-17.** The RX band relay assertion is dropped, since the spec treats the relays as a bench
  addition. They belong to T-A3-70 since 3354b2c4. The tuning to the phase word's frequency is a
  part that needs a tone at the radio.
- **T-B6-15 and -16.** RadioRates takes the DDC0 rate from net.log's DDC0 sends inside windows that
  hw.observe's t_us brackets. Elsewhere it uses the host-time rate.
- **T-B6-12.** The fpga.rx tone is set at 1000 Hz, level 0.9 of full scale (2^23). Both values are
  tb's own test signal. fpga.rx was already a fixture in PRODUCT-RUNNER and tb.
- **Catalogue.** The header's spec commit changes 57a5ef9e -> 7d7554bd, tb's own spec import, which
  is byte-identical to 3354b2c4 (review 120).
- openg7250 reports 1383 units OK.

## Checks

- Token scan (r67/scan.py) hits:
  - 7.1 and 21.2 MHz are test frequencies in the amateur bands.
  - 122.88 MHz is the protocol's fixed phase-word clock. The spec gives it in B3.8 and
    annex-aethersdr (P2Protocol.h), and tb already used it at 61c685c2 (p2.py, t_p2.py,
    t_radio_bodies.py). It is the host protocol's scale, not a board crystal, so D1 does not
    apply.
- Ports 1027 and 1035, net.log, hw.observe, key.log, rf.log and fpga.rx are cleared
  bench-interface names.
- No pin, register, stock sequence, timing or value, EEPROM calibration or crystal value appears.

## Verdict

CLEARED, no findings. The cleared head is now tb 647625b8. No findings are open.
