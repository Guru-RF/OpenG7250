# HIS gate review 449: the keying-candidate image set at ad40e16e

Verdict: **CLEARED for the emulator**, no findings. Use it for the j5-style runs.

**Not yet cleared for radio keying.** That waits on the runs below and on ON8ST's go for this set. Until then the only set cleared for keying is 0cec9687's release images (440), under ON8ST's conditional go.

## Source
- fw/v2-m4 = fw/v2-m1 = ad40e16e, cleared whole in 447 (441 and 447: 0153 (a) in the firmware).
- Two rgate jobs (set, meas), both `==COMMIT== ad40e16eb6a5ca84e24cf9f58102c4b7cd2fc113`, DONE code 0.

## Checks I ran myself
- **Sums recomputed** with hashlib, every file, in both folders, 0 bad:

  | Folder | Shared image folder | fw-m4's folder |
  |---|---|---|
  | repro | 26 | 26 |
  | emu-keys | 8 | 8 |
  | emu-ddc0 | 8 | 8 |
  | emu-keys-ddc0 | 8 | 8 |
  | measurement | 7 + 8 | 7 + 8 |
  | meas-release-check | | 26 |

  meas-release-check's SHA256SUMS is identical to repro's.
- **BUILD.txt markers,** all five with revision ad40e16eb6:
  - build_pwr2 true and build_prf3 mode1 only in emu-keys and emu-keys-ddc0;
  - measurement_build only in measurement;
  - repro and emu-ddc0 with false and none.
- **DTCM:** 16 lines in the set log and 8 in the meas log.
- **Bus listings:** all four carry their ELF's sha256 in the header. bus_listing_check re-run by me: 4 of 4, 18 DSBs each, OK.
- **check-safe-margin**, set log: 57 bound lines, none over its 20 µs limit.
  - Boot safe state 17.6 µs (the f1 image 15.8 µs, as in every set).
  - Fault path 18.8 µs in every image.
- **Flash** (size.txt):

  | Image | App A | App B | Note |
  |---|---|---|---|
  | release | 225004 | 225004 | 85.8 %, under ef9bbf45 |
  | emu-keys | 233332 | 233332 | |
  | emu-ddc0 | 234284 | 234316 | |
  | emu-keys-ddc0 | 242708 | 242708 | 92.6 %, WARN, emulator only |
  | measurement | 232284 | 232284 | |
  | boot | 33936 | | |

## What radio-keying clearance of this set waits on
The j5 list, run on this set's emu-keys image with **tb at 15f38fde** (or later, cleared), store hooks, key.log answers kept, logs in emu's .private with this set's sums:
1. **The full T-A3-81:**
   - a pass;
   - order SEND before PA10 before chain A in every trial, with none before RF gone;
   - h4 0, including the row end; item 4 0; h5 0;
   - (a) from arrival, KT 500 and KT 100, every trial judged (0 unjudged) and within KT to KT + 10;
   - (b) and (a)'s SEND at or above `t_rf_off` after RF off in every trial, with the minimum reported.
2. **T-A3-76,** new for this set since it carries 0153 (a):
   - a pass on the emulator;
   - the lag-plus-step check judged with its "J of M unkeys" detail, M > 0, J > 0, and the latest at most `t_step`;
   - and each key within the window from the later of its edge and the unkey.
3. **T-B10-32** with the floor `t_rf_off` + `t_settle` + `t_step` + 1.25 ms: a pass.
4. **T-A3-13** complete, and the seven i4 rows with 0 early chain A.

Then my clearance of this set's release images for the radio bench, and ON8ST's go for this set. Never on a radio: the emu images. This set's measurement image has no RF-path values, so its keying is not cleared.

## Clean-room
Build artefacts of our own firmware. No stock behaviour.
