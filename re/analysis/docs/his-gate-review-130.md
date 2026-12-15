# HIS gate review 130: tb/v1.1 3f315ac9..2b43eeea

Date: 2026-12-15. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The range starts at the cleared head tb 3f315ac9 (review 128), so there is no gap. It is one commit
with no merge, by on8st, and the start is an ancestor of the end. On origin, tb/v1.1 = 2b43eeea.

### tb 2b43eeea (4 files, +134 -3)

- T-A3-72's DUC0 I&Q feed is now placed in emulated time with net.inject, through the new
  t_m3_caps.InjectedFeed.
  - It places one packet of 240 samples every 1250 µs, which is 192 ksps, at 0.05 of full scale.
  - It makes one net.inject call per 250 ms, and a thread keeps the stream 150 ms ahead of the
    radio's clock (hw.observe).
  - Sequence numbers continue across calls. The host's own paced feed is stopped.
  - A placing failure is a RunnerFault at the block's end.
- iq_feed picks InjectedFeed where net.inject and hw.observe are offered. Otherwise, on the model,
  it uses Load as before.
- **Why.** In emu ek35 the host-paced feed reached the emulator in bursts. Half the datagrams were
  dropped and DUC0 underflowed (status byte 30 bit 2) from 58 ms after the key.
- **Values.** Port 1029, 240 samples per packet and 192 ksps are P2 protocol figures, already in tb
  and the spec. The underflow bit is the product's own status. The 0.05, 250 ms, 150 ms and 30 ms
  are tb's own budgets.
- New unit test_injected_feed.py. openg7250 reports 1400 units OK.

openg7250 also announced decision 0141 (DUC I&Q burst figures, accepted as option (a)). It is not
in this range and will be reviewed when its spec range comes.

## Checks

- Token scan (r67/scan.py): no hits.
- No pin, register, stock sequence, timing or value, EEPROM calibration or crystal value appears.

## Verdict

CLEARED, no findings. The cleared head is now tb 2b43eeea. No findings are open.
