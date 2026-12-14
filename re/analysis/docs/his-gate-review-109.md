# HIS gate review 109: tb/v1.1 16b1aeb4..654d87e8, emu/bench dcdf0d8b..85e97f47

Date: 2026-12-14. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Ranges

Both ranges start at their cleared heads, so there is no gap: tb 16b1aeb4 (review 106) and emu/bench
dcdf0d8b (review 95). Each range is one commit with no merge, and each start is an ancestor of its
end. On origin, tb/v1.1 = 654d87e8 and emu/bench = 85e97f47.

### emu/bench 85e97f47 (re/emu only, 4 files, +114 -6), pre-checked 2026-12-14

- New endpoint field `radio.formers`: every address the radio held in the run, oldest first, up
  to eight. Each entry is {ip, current, connect: {1024, 7251}}, with local ports B + 1340 + k
  and B + 1370 + k.
- The field is in PRODUCT-RUNNER.md, the bench bridge (benchnet.py), bridge_frames_check and the
  fakebench.
- The docs name the CH394's SIPR, which is why a probe is dropped as "not our address". That is
  emulator text in re/emu, the RE side. It does not reach tb.

### tb 654d87e8 (3 files, +64 -7)

- T-A1-35 and T-A1-30 take the old address's mapping from radio.formers through the new
  former_net_for(ctx, ip), skipping the entry marked current. radio.former is the fallback.
- A second earlier address can now be judged. ek27 left that check unjudged.
- The tb text says only that a datagram to an entry's local port reaches the radio with that
  address as destination. That is bench-interface wording, with no chip register.

## Checks

- Token scan (r67/scan.py): no hits in either range.
- Ports 1024 and 7251 are the product's protocol ports. radio.former, radio.connect and net.log
  are cleared bench-interface names.
- No pin, chip register in tb, stock sequence, timing or value, EEPROM calibration or crystal value
  appears.

## Verdict

CLEARED, no findings. The cleared heads are now tb 654d87e8 and emu/bench 85e97f47. Review 94 N1
stays open for the next 0139 touch.
