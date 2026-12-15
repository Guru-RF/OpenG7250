# HIS gate review 138: tb/v1.1 3725c565..0988b48b

Date: 2026-12-15. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The range starts at the cleared head tb 3725c565 (review 134), so there is no gap. It is four
commits with no merge, all by on8st, and the start is an ancestor of the end. On origin,
tb/v1.1 = 0988b48b. The commits touch 12 files, +345 -17.

### The commits

- **54a7966e, T-B10-50.** The unkey is judged as RF off: key.log's release less t_rf_off on a
  guard-time build, through the existing rf_off_guard_us (review 126). t_rf_off is tb's simulated
  value.
- **9a6790a8, T-B5-13 and T-B5-16.**
  - T-B5-13 follows B5.8: on the slow link, a run is answered with LINK_STATUS refusal reason 1.
    The session's end (TX_ARM_STATE disarmed with LINK_DOWN, TX_STATE bit 0 clear) is read in the
    restarted session, since the drop reason stays until the next drop (Table A3-1).
  - T-B5-16's DDC0 checks are parts where the build offers no DDC0.
- **951054f3, T-A3-72.** The DUC0 I&Q comes from the emulator's duc.feed where offered (DucFeed).
  Otherwise it uses net.inject or Load as before. duc.feed was cleared on the emu side in review 132.
- **0988b48b, T-EMU-BUSLOAD-192, -96 and -48.** Information rows for "0142": uncounted and not
  judged, as T-EMU-IDLE.
  - Unkeyed, a P2 session runs with DDC0 at the row's rate and duc.feed at 192 kS/s, for 60 s of
    radio time.
  - The rows report the GET_STATS differences, the DDC0 sequence gaps, status byte 30 bit 0, and
    bus.load's share and spi6_busy_us.
- openg7250 reports 1412 units OK.

## Findings

- **N1 (nit): `spi6_busy_us` in tb.**
  - 0988b48b brings the MCU peripheral name SPI6 into tb for the first time. tb had 0 mentions at
    3725c565, and the spec has none.
  - SPI6 is a cleared HIS fact: HIS 40, the CH394 on SPI6, VERIFIED in the firmware analysis. So
    this is not a leak, and fw already names SPI6.
  - Still, tb is meant to speak in bench-interface terms. A neutral field name for the network chip
    bus, such as `net_bus_busy_us`, would keep tb free of MCU peripheral names.
  - Suggested fix: emu names the field neutrally when it documents bus.load, and tb follows. This
    does not block the range.

## Watch item

The 0988b48b rows read the fixture bus.load (share, spi6_busy_us, window_us). It has no documented,
cleared form yet: emu/bench on origin is at 0c3fff91 (review 132), where bus.load has 0 mentions.
The rows also cite decision 0142, which is not in spec/draft bca3978f.

- The rows are information only, so no verdict rests on them.
- tb uses bus.load and its fields as given only after the gate reviews the emu range that brings
  bus.load, and 0142 is reviewed when its spec range comes.

## Checks

- Token scan (r67/scan.py) hits:
  - spi6_busy_us, N1 above;
  - catalogue titles naming 0142 and port 1029;
  - the import line;
  - LINK_STATUS and TX_ARM_STATE bit fields, which are the product's own registers (B8).
- No pin, stock sequence, timing or value, EEPROM calibration or crystal value appears.

## Verdict

CLEARED with one nit (N1) and one watch item (bus.load and 0142). The cleared head is now tb
0988b48b.
