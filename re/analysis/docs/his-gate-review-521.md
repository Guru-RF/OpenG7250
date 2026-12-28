# HIS gate review 521: the image set at f43176d2 (the keying candidate)

Verdict: **CLEARED for the emulator**, no findings. Use it for the keying runs and the count, which emu is running.

**Not yet cleared for radio keying.** That waits on 510's list on this set and ON8ST's go. Until then no set is cleared for keying.

## Source
- fw/v2-m4 = fw/v2-m1 = f43176d2 (520: T-A3-76's lag fix (a)).
- It carries over 0b86cc4f (510) only f43176d2.
- Two rgate jobs, set (my77gvra) and measurement (my77n4eb), both `==COMMIT== f43176d232b8bdb7b47152517fd7bb8bd2b7684d`, DONE code 0.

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
- **BUILD.txt markers,** all five with revision f43176d232:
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
  | release | 224940 | 224940 | as 520's full line, a saving |
  | emu-keys | 233396 | 233396 | |
  | emu-ddc0 | 234220 | 234220 | |
  | emu-keys-ddc0 | 242724 | 242772 | 92.6 %, WARN, emulator only |
  | measurement | 232236 | 232204 | |
  | boot | 33936 | | |

## What radio-keying clearance of this set waits on
510's list, unchanged, on this set's emu-keys image with tb at 0a5aab3f or later (0cc74f64 now):
1. **The full T-A3-81,** as in 440.
2. **T-A3-76:** a pass, the lag check's J > 0 and the latest at most `t_step`, against key.log's rf (or the DAC 0 + 50 µs, 517). That is the item 0b86cc4f missed and 520 fixes.
3. **T-B10-32:** a pass, from the key to RF off. Its only accepted part is the model's zero-samples part (511).
4. **T-B10-51:** a pass with at least 100 planned repeats of case (2) clean, the break-in-clear PTT case judged per 2ba134a1, and at `p_rf2_recommand` 0 (HIS-07).
5. **T-A3-13** complete, with no timing part beyond the read period (513), and the seven i4 rows with 0 early chain A.
6. **The keying-rows count on this set** with no keying fail.

Then my clearance of its release images for the radio bench, with nothing connected to the rear SEND contact until P-SYS-8, and ON8ST's go.
- The emu images never go on a radio.
- This set's measurement image has no RF-path values, so its keying is not cleared.

## Clean-room
Build artefacts of our own firmware. No stock behaviour.
