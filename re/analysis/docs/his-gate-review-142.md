# HIS gate review 142: tb/v1.1 3e716694..a2b2763e

Requested by openg7250 (15 Dec). Cleared tb head before: 3e716694 (review 139).
Gap check: `git log 3e716694..a2b2763e` holds exactly b9e4920b and a2b2763e; 3e716694 is an ancestor; a2b2763e is origin/tb/v1.1.

## Scope

- b9e4920b: T-EMU-BUSLOAD-192, -96, -48 follow the session: bus.load started at the session start and read every 100 ms of radio time until the session ends (no DDC0 or status packet for 1.1 s of radio time while keepalives go on, B5.6) or 60 s; GET_STATS before and right after the end (None where the radio does not answer); IDENTIFY uptime watched 3 s of radio time for a reset; READ_LOG since the start. All information lines, not judged. Catalogue text (build.py, catalogue.json, catalogue.md) follows.
- a2b2763e: t_m3_caps.InjectedKeepalive: run = 1 High Priority packets (port 1027) placed one per 100 ms of radio time with net.inject, kept 300 ms ahead in 500 ms chunks; the stop (run = 0) placed after the last. The BUSLOAD rows use it where net.inject is offered.
- Units: test_emu_measure.py reshaped to the new row (old asserts for the fixed 60 s window removed, information only); test_injected_feed.py gains the keepalive test.

## Checks

1. Token scan (r67 scan.py) over the full diff and over both commit messages: no hit. No pin, register, address, peripheral name, bus clock or chip name in tb.
2. Fixtures used: duc.feed, bus.load (t_us, window_us, net_bus_busy_us, share), hw.observe, net.inject: all cleared bench names (reviews 132, 139, 141). net_bus_busy_us is the name settled in review 139/141.
3. Protocol facts used: ports 1027/1029, the High Priority run bit, the 1.1 s session watchdog (B5.6), GET_STATS, IDENTIFY uptime, READ_LOG: spec/product terms, no HIS content.
4. Timing constants (100 ms read, 1.1 s session gone, 3 s reset watch, keepalive lead and chunk) are bench choices or spec B5.6; none is a stock-firmware value or a hardware figure.
5. "MCU reset on its watchdog" in the messages and a mock log text: generic behaviour observed on the emulator, no register or mechanism named. Not a leak.
6. Safety (0023, 0025): rows stay unkeyed (h._own_iq, no PTT, no TX path); the stop is placed last so no injected keepalive restarts a session after the row ends. No risk.

## Watch item

Decision 0142 is still not in spec/draft (cleared head bca3978f). The T-EMU-BUSLOAD rows remain information only, as before; review again when 0142's spec range comes.

## Verdict

CLEARED, no findings. Cleared tb/v1.1 head: a2b2763e.
