# HIS gate review 134: tb/v1.1 2b43eeea..3725c565 (T-B10-54)

Date: 2026-12-15. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The range starts at the cleared head tb 2b43eeea (review 130), so there is no gap. It is two
commits with no merge, both by on8st, and the start is an ancestor of the end. On origin,
tb/v1.1 = 3725c565. The commits touch 11 files, +397 -10.

### 0e0906f9: spec import

product/spec's r1.0-pr-checklist, 0141, CHANGELOG, network-interface and traceability-auto are
byte-identical to spec/draft 55f4b1e6, cleared in review 131. The catalogue follows.

### 3725c565: T-B10-54 (new t_duc_burst.py, units, catalogue)

- While keyed, the row places with net.inject:
  - a 150 ms lead-in at 1250 µs;
  - a pair at wire speed, 121 µs apart, with no third within 2.5 ms;
  - 40 packets 1 ms apart;
  - a tail.
- It judges four things:
  - every injected packet is taken (net.log);
  - gap_1029 does not rise (GET_STATS);
  - status byte 30 bit 2 (DUC0 underflow) stays 0;
  - the radio stays keyed (rf.log).
- The High Priority packets are also placed in emulated time: PTT, then a keepalive every 20 ms.
- **Values.**
  - The pair, 2.5 ms, 1 ms and the count of 40 are 0141's figures.
  - 121 µs is a 1444-byte packet with framing on a 100 Mbit/s link. That is arithmetic, as T-B5-20
    already does.
  - 1250 µs and 240 samples are 192 ksps, a protocol figure.
  - AMP 0.05 and the lead and tail times are tb's own.
- openg7250 reports 1407 units OK.

## Checks

- Token scan (r67/scan.py): the only tb hit is the import line in __main__.py, which matches a
  module name. The spec hits are those of review 131.
- net.inject, net.log, rf.log, hw.observe and gap_1029 are cleared bench-interface names.
- No pin, register, stock sequence, timing or value, EEPROM calibration or crystal value appears.

## Verdict

CLEARED, no findings. The cleared head is now tb 3725c565. No findings are open.
