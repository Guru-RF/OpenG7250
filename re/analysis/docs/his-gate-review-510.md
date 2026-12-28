# HIS gate review 510: the image set at 0b86cc4f (the keying candidate)

Verdict: **CLEARED for the emulator**, no findings. Use it for the keying runs and the count, which emu has started.

**Not yet cleared for radio keying.** That waits on the runs below and ON8ST's go for this set. Until then no set is cleared for keying.

## Source
- fw/v2-m4 = fw/v2-m1 = 0b86cc4f (508: the fix for 73a8d45a's findings, B10.5's underflow from the key and HIS-07's give-up wait).
- It carries over 73a8d45a only 0b86cc4f, so it has 0153 (a), the T-B10-51 fix, the console fix and 508.
- Two rgate jobs, set (my74328q) and measurement (my749xtm), both `==COMMIT== 0b86cc4fbfa58b04c0f13e36795b2d7a2b21fc97`, DONE code 0.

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
- **BUILD.txt markers,** all five with revision 0b86cc4fbf:
  - build_pwr2 true and build_prf3 mode1 only in emu-keys and emu-keys-ddc0;
  - measurement_build only in measurement;
  - repro and emu-ddc0 with false and none.
- **DTCM:** 16 lines in the set log and 8 in the meas log.
- **Bus listings:** all four carry their ELF's sha256 in the header. bus_listing_check re-run by me: OK.
- **check-safe-margin**, set log: 57 bound lines, none over its 20 µs limit.
  - Boot safe state 17.6 µs (the f1 image 15.8 µs).
  - Fault path 18.8 µs in every image, unchanged.
- **Flash** (size.txt):

  | Image | App A | App B | Note |
  |---|---|---|---|
  | release | 225036 | 225068 | identical to 73a8d45a's, though the code changed |
  | emu-keys | 233524 | 233524 | |
  | emu-ddc0 | 234316 | 234348 | |
  | emu-keys-ddc0 | 242852 | 242868 | 92.6 %, WARN, emulator only |
  | measurement | 232364 | 232348 | |
  | boot | 33936 | | |

  The release flash being unchanged is possible when alignment absorbs the change. 439's rule is for commits with no product change, so this is noted, not checked further.

## What radio-keying clearance of this set waits on
463's list, as refined since, on this set's emu-keys image with **tb at 0a5aab3f or later** (9ad45f2a now, which has `p_rf2_recommand`), store hooks, key.log answers kept, and logs in emu's .private with this set's sums:
1. **The full T-A3-81,** as in 440:
   - a pass;
   - order in every trial, none before RF gone;
   - h4, item 4 and h5 0;
   - (a) from arrival, KT 500 and 100, 0 unjudged, within KT to KT + 10;
   - SEND at or above `t_rf_off` in every trial, with the minimum.
2. **T-A3-76:** a pass, with the lag check's J > 0 and the latest at most `t_step`.
3. **T-B10-32:** a pass, from the key of A3.1a to RF off (503, 506).
4. **T-B10-51:**
   - a pass, every case judged;
   - case (2) with at least 100 planned repeats clean;
   - the break-in-clear PTT case judged by no SEND step, no RF and no drive, then unkeyed (2ba134a1, 506);
   - **the PTT case at `p_rf2_recommand` 0, judged** (the byte read back 0), showing the T/R relay back only after its settle (HIS-07, 507, 508).
5. **T-A3-13** complete, and the seven i4 rows with 0 early chain A.
6. **The keying-rows count on this set** with no keying fail.

Then my clearance of its release images for the radio bench, **with nothing connected to the rear SEND contact** until P-SYS-8 (509), and ON8ST's go for this set.
- The emu images never go on a radio.
- This set's measurement image has no RF-path values, so its keying is not cleared.

## Clean-room
Build artefacts of our own firmware. No stock behaviour.
