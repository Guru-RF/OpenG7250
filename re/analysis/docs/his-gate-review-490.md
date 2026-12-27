# HIS gate review 490: the image set at 73a8d45a (the keying candidate)

Verdict: **CLEARED for the emulator**, no findings. Use it for the keying runs and the count.

**Not yet cleared for radio keying.** That waits on the runs below and ON8ST's go for this set. Until then no set is cleared for keying (453).

## Source
- fw/v2-m4 = fw/v2-m1 = 73a8d45a (483: the console fix).
- It carries over 08e38ede (463, the T-B10-51 fix): 63ed54e0 and 0b530496 (docs, 464 and 470), d975f532 (build tool, 471 and 472) and 73a8d45a.
- So it has 0153 (a), the T-B10-51 fix and the console fix. That is what 483 said the next candidate must hold.
- Two rgate jobs, set (my60nqh7) and measurement (my60zqf3), both `==COMMIT== 73a8d45a004aac40c2c38d2781d71ad8bb4eb214`, DONE code 0.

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
- **BUILD.txt markers,** all five with revision 73a8d45a00:
  - build_pwr2 true and build_prf3 mode1 only in emu-keys and emu-keys-ddc0;
  - measurement_build only in measurement;
  - repro and emu-ddc0 with false and none.
- **DTCM:** 16 lines in the set log and 8 in the meas log.
- **Bus listings:** all four carry their ELF's sha256 in the header. bus_listing_check re-run by me: OK.
- **check-safe-margin**, set log: 57 bound lines, none over its 20 µs limit.
  - Boot safe state 17.6 µs (the f1 image 15.8 µs).
  - Fault path 18.8 µs in every image.
- **Flash** (size.txt):

  | Image | App A | App B | Note |
  |---|---|---|---|
  | release | 225036 | 225068 | as 08e38ede |
  | emu-keys | 233492 | 233524 | |
  | emu-ddc0 | 234316 | 234348 | |
  | emu-keys-ddc0 | 242868 | 242868 | 92.6 %, WARN, emulator only |
  | measurement | 232332 | 232300 | |
  | boot | 33936 | | |

## What radio-keying clearance of this set waits on
The list from 463, unchanged apart from the tb head. On this set's emu-keys image, with **tb at 22c6f122 or later** (cleared; c477c499 is the head now), store hooks, key.log answers kept, and logs in emu's .private with this set's sums:
1. **The full T-A3-81,** as in 440:
   - a pass;
   - order in every trial, none before RF gone;
   - h4, item 4 and h5 0;
   - (a) from arrival, KT 500 and 100, 0 unjudged, within KT to KT + 10;
   - SEND at or above `t_rf_off` in every trial, with the minimum.
2. **T-A3-76:** a pass, with the lag check's J > 0 and the latest at most `t_step`.
3. **T-B10-32:** a pass.
4. **T-B10-51:** a pass, every case judged, with case (2) repeated, N ≥ 100 (105 is fine) and **at least 100 planned repeats clean** (467).
5. **T-A3-13** complete, and the seven i4 rows with 0 early chain A.
6. **The keying-rows count on this set** with no keying fail. ON8ST tied the go to a count without new keying faults.

Then my clearance of its release images for the radio bench, and ON8ST's go for this set.
- The emu images never go on a radio.
- This set's measurement image has no RF-path values, so its keying is not cleared.

## Clean-room
Build artefacts of our own firmware. No stock behaviour.
