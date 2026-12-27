# HIS gate review 389: fw/v2-m4 90edbd24..19d23008

Verdict: **CLEARED**, all three commits, no findings. 385 N1 is closed, except the ATU, for the reason fw-m4 gives. 253cc532 is a temporary measurement, cleared for one image set and one emulator count. Its revert is to be checked.
Cleared fw/v2-m4 head: 19d23008.

## Range
- 90edbd24 (cleared in 387) is an ancestor of origin/fw/v2-m4 19d23008. Three commits, no merges.
- Author and committer are on8st <258096273+on8st@users.noreply.github.com> on all three.
- Six files changed (+172 -41).
- Saved in .work/clean-room/r389/.

## Full lines
Each commit's own log shows 325 "test result: ok" with none failing, FULL-LINE-OK 2, eleven ==RUN== and eleven CLIPPY-OK, no FAILED, its own ==COMMIT==, and "rgate: ended DONE code 0".

| Commit | Flash A | Flash B |
|---|---|---|
| bc0f9e93 | 224588 | 224620 |
| 253cc532 | 225420 | 225452 |
| 19d23008 | 225452 | 225452 |

253cc532's +832 puts the chain 352 over ef9bbf45 on each slot. openg7250 accepts that for one image set and one emulator count, and a revert commit is to restore it.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: three, each replaced.
  - The order test's t_rf_off assert moves under cfg(not(prf3-mode0)). It is joined by "RF gone before the T/R step" in both builds.
  - The load line's bounds become < 1950 and > 1860, following the new LOAD_LINE_MAX.
  - The STEP constants' assert covers STEPS 22.

## Commits
1. **bc0f9e93 (tests only), 385 N1.**
   - The order test gains Table A3-2's SWR UNKEY entry (a reverse-power sample far above S2, T-A3-81 (b)'s path) and the CWX cap. Each runs the one unkey sequence in item 4's order.
   - The ATU tune cannot run in this rig (NotCalibrated). Its ends go through the same unkey (reason 11) and unkey_limit as the maximum TX time, which keypath's own ATU tests show. I accept that.
   - In prf3-mode0, the `t_rf_off` gap is not asserted (RF gone comes by reading), but the order is.
2. **253cc532, a temporary measurement** (openg7250's call (a)).
   - Keyed beside a DUC stream, a management request's three parts are kept as maxima on the load line:
     - step_kghandle_us (server.handle);
     - step_kglimits_us (the effects and the limits' update, or the fault sync);
     - step_kgsend_us (the reply's send).
   - These are kept outside the long-pass sums and the per-second loads (step_max). LOAD_LINE_MAX goes from 1830 to 1950 and STEPS from 19 to 22.
   - It is measurement only, with no behaviour change. It is the measurement 374 N1 asked for: which part of a keyed request reaches 1.4 ms.
3. **19d23008, the console in 32-byte chunks.**
   - The ~1950-byte load line was copied into the console ring in one critical section. emu's PCs (console::write_bytes, console::pump) showed it held the DRDY service off for 173 and 262 µs: two late reads, rx_late +2, in T-B11-18.
   - write_bytes now copies 32 bytes per critical section. The bytes, their order and the DROPPED counting are the same. A layout pin checks one critical section per chunk.
   - The only new possibility is an interrupt-level print between two chunks of a line, which is cosmetic.
   - This is a real fix for late DRDY services, the B11.7 counting. The longer line from 253cc532 made it show, but the cause predates it.

## Clean-room
Our own firmware's tests, measurement and console. No hardware fact, no stock behaviour.

## For the revert
When 253cc532 is reverted, I will check three things:
- the three steps and LOAD_LINE_MAX go back, or stay if the split keeps them, with flash back under ef9bbf45;
- 19d23008's chunking stays;
- the measured maxima are reported in bench terms before the split is decided.
