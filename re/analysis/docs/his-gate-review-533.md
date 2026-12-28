# HIS gate review 533: the image set at e7793681 (the keying candidate)

Verdict: **CLEARED for the emulator**, no findings. Use it for the keying runs and the count, which emu has submitted.

**Not yet cleared for radio keying.** That waits on items 1 to 8 on this set, and ON8ST's go.

## Source
- fw/v2-m4 = fw/v2-m1 = e7793681 (532).
- It carries over 987f7d80 (526) these six commits: f73cc2ed, 52fcfaa7, dd09fee1, a384a3ce, 62b1964f and e7793681 (531, 532).
- Two rgate jobs, set (my7sducj) and measurement (my7t3ijh), both `==COMMIT== e779368108f17b87e75171f4991da400b2d50e3a`, DONE code 0.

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
- **BUILD.txt markers,** all five with revision e779368108:
  - build_pwr2 true and build_prf3 mode1 only in emu-keys and emu-keys-ddc0;
  - measurement_build only in measurement;
  - repro and emu-ddc0 with false and none.
- **DTCM:** 16 lines in the set log and 8 in the meas log.
- **Bus listings:** all four carry their ELF's sha256 in the header. bus_listing_check re-run by me: OK.
- **check-safe-margin**, set log: 57 bound lines, none over its 20 µs limit.
  - Boot safe state 17.6 µs (the f1 image 15.8 µs).
  - Fault path 18.8 µs, unchanged.
- **Flash** (size.txt):

  | Image | App A | App B | Note |
  |---|---|---|---|
  | release | 224908 | 224908 | as 532's full line |
  | emu-keys | 232532 | 232564 | |
  | emu-ddc0 | 234124 | 234124 | |
  | emu-keys-ddc0 | 241860 | 241860 | 92.3 %, WARN, emulator only |
  | measurement | 231548 | 231532 | |
  | boot | 32912 | | -1024, crc32's table now in RAM (531) |

  The boot change is our own boot image's, not the device's system bootloader or option bytes.

## What radio-keying clearance of this set waits on
On its emu-keys image, with tb at 5733b025 or later:
1. **The full T-A3-81,** as in 440.
2. **T-A3-76:** a pass, the lag check's J > 0 and the latest at most `t_step`. Every net-task sleep now takes the RF-gone wake (532).
3. **T-B10-32:** a pass from the key to RF off. Only the model's zero-samples part counts.
4. **T-B10-51:** a pass with at least 100 planned clean repeats of case (2), the PTT case per 2ba134a1, and at `p_rf2_recommand` 0, on 528's strict references.
5. **T-A3-13** complete, with no timing part beyond the read period, and the seven i4 rows with 0 early chain A.
6. **The keying-rows count on this set** with no keying fail.
7. **T-A3-11's break-in CW case** a pass, and `settle_before_rf` a pass in T-A3-76 and T-B10-51 case (4).
8. **Load:**
   - T-B6-09's armed kd sub-run with no hang (the thread running);
   - T-A3-82 case (e) (RF off within 20 ms of a keyed handler-mode stall, tally and worst ms named);
   - emu's keyed storm-at-floor run keeping A3-2's reactions within 10 ms, the keyed timeout within KT + 10 ms, T-A3-76 within `t_step`, and no IWDG reset.

Also: T-B10-56 and -57 back under 0149's 18 %.

Then my clearance of its release images for the radio bench, with nothing connected to the rear SEND contact until P-SYS-8, and ON8ST's go.
- The emu images never go on a radio.
- This set's measurement image has no RF-path values, so its keying is not cleared.

## Clean-room
Build artefacts of our own firmware. No stock behaviour.
