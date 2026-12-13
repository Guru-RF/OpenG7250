# HIS gate review 93: tb/v1.1 b653ae40..8743ad3a

Date: 2026-12-13. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The cleared tb head is b653ae40 (review 92), so there is no gap. The range is one commit, 8743ad3a,
with no merge, in 3 files (+145 -4). On origin, tb/v1.1 = 8743ad3a.

- Review 92's N1 is fixed. t_emu_a3.py's T-A3-73 docstring now says "the forward reading (raw 2048)"
  and no longer names an ADC channel number. I searched tb's bench text at 8743ad3a for an ADC
  channel or input number and found none. The only "channel 2" is the PA DAC bias channel in a unit
  test (test_dhcp_keyed.py:47), which is cleared HIS 85.
- T-A1-35: "nothing answers at the old address" (A1.11a) is judged through radio.former and
  net.log where the endpoint reaches the radio through radio.connect. The probes must show in
  net.log as dropped "not our address" and never as to_radio. Where the endpoint names no former
  address or has no net.log, the case is a part.

## Checks

- Token scan (r67/scan.py): no hits.
- radio.former, radio.connect and net.log (peer, dir, reason) are bench-interface names. Ports 1024
  and 7251 belong to the product's protocol. No pin, chip register, stock-firmware behaviour,
  EEPROM calibration or crystal value appears.

## Verdict

CLEARED, no findings. Review 92 N1 is fixed. The cleared tb head is now 8743ad3a.
