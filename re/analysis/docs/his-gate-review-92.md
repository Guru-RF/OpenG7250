# HIS gate review 92: tb/v1.1 21a84a9e..b653ae40

Date: 2026-12-13. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The cleared tb head is 21a84a9e (review 87), so there is no gap. The range holds 6 commits, no
merges, in 11 files under testbench/ (+318 -33). On origin, tb/v1.1 = b653ae40.

- 19944b2a T-A1-35: a lease is any address in the bench server's subnet (RFC 2131 INIT-REBOOT), and
  other_than picks the renewal's address.
- a0c98125 T-A3-73: the forward reading is set 50 ms after the PTT, once keyed, and back to 0
  before the unkey.
- 3e16b119 T-A1-30 also runs on the emulator, with the address write timed against RF off from
  sock.log (review 87).
- 3ced5ad4 T-A3-03: timeout_s 150. The step times come from the P-SEN-4 filter, tb's simulated
  5 s.
- 228c54e8 push order: an unkey and a drop in one push count as consistent (A3.2 orders the acts,
  not the registers in a push).
- b653ae40 T-A1-86: each cut is judged against the commit word of its own compaction, read from
  the begin record (store map 0104, as fw 4eda4238 words it).

## Checks

- Token scan (r67/scan.py) hits:
  - flash addresses 0x080C0000, 0x080C00C0..0x080C0100, 0x080E0100 and 0x08100000: the product's
    own store map (0104), already in cleared tb;
  - register addresses 0x0200, 0x0202 and 0x0203: the product's B8 map.
  No chip register and no pin.
- Values: the 2048 raw word and 100 W, the 5 s filter, the DHCP subnet and the I 64 LSB feed are
  tb's simulated set or bench choices.

## Nit N1 (not blocking)

t_emu_a3.py:656, the docstring of the T-A3-73 keyed reading, says "forward channel 2 at 2048". The
commit message of a0c98125 says the same. "Channel 2" is the forward detector's ADC input number.
HIS 85 clears the pin (PF11, forward-power detector, VERIFIED) but no ADC channel number. The
number comes from the MCU's public pin table or the emulator's model, and it is a hardware map
detail tb does not need. Put "the forward reading (raw 2048)" in its place. The commit message
cannot change; that is accepted.

## Verdict

CLEARED, one nit (N1). The cleared tb head is now b653ae40.
