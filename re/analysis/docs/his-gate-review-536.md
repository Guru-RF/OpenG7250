# HIS gate review 536: the image set at 040ac513 (the keying candidate)

Verdict: **CLEARED for the emulator**, no findings. Use it for the keying runs and the count.

**Not yet cleared for radio keying.** That waits on items 1 to 8 and 0149's 18 % on this set, and ON8ST's go.

## Source
- fw/v2-m4 = fw/v2-m1 = 040ac513 (535, DL1's two counts).
- It carries over e7793681 (533) only 040ac513.
- Two rgate jobs, set (my8ln6ug) and measurement (my8mskag), both `==COMMIT== 040ac513ba120cd473e42aec30f998e1599de8dc`, DONE code 0.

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
- **BUILD.txt markers,** all five with revision 040ac513ba:
  - build_pwr2 true and build_prf3 mode1 only in emu-keys and emu-keys-ddc0;
  - measurement_build only in measurement;
  - repro and emu-ddc0 with false and none.
- **DTCM:** 16 lines in the set log and 8 in the meas log, as for 987f7d80 and e7793681.
- **Bus listings:** all four carry their ELF's sha256 in the header. bus_listing_check re-run by me: OK.
- **check-safe-margin**, set log: 57 bound lines, none over its 20 µs limit.
  - Boot safe state 17.6 µs (the f1 image 15.8 µs).
  - Fault path 18.8 µs, unchanged.
- **Flash** (size.txt):

  | Image | App A | App B | Note |
  |---|---|---|---|
  | release | 224908 | 224940 | as 535's full line; 160 B margin |
  | emu-keys | 232564 | 232564 | |
  | emu-ddc0 | 234220 | 234220 | |
  | emu-keys-ddc0 | 241940 | 241940 | 92.3 %, WARN, emulator only |
  | measurement | 231532 | 231564 | |
  | boot | 32912 | | |

## What radio-keying clearance of this set waits on
On its emu-keys image, with tb at 1609032a or later:
1. **The full T-A3-81,** as in 440.
2. **T-A3-76:** a pass, the lag check's J > 0 and the latest at most `t_step`.
3. **T-B10-32:** a pass from the key to RF off. Only the model's zero-samples part counts.
4. **T-B10-51:** a pass with at least 100 planned clean repeats of case (2), the PTT case per 2ba134a1, and at `p_rf2_recommand` 0, on 528's references.
5. **T-A3-13** complete, with no timing part beyond the read period, and the seven i4 rows with 0 early chain A.
6. **The keying-rows count on this set** with no keying fail.
7. **T-A3-11's break-in CW case** a pass, and `settle_before_rf` a pass in T-A3-76 and T-B10-51 case (4).
8. **Load:**
   - T-B6-09's armed kd sub-run with no hang;
   - T-A3-82 case (e), with its tally and worst ms;
   - the keyed storm-at-floor run in the 900 µs block form (535 N1), naming the thread's share, keeping A3-2's reactions within 10 ms, the keyed timeout within KT + 10 ms, T-A3-76 within `t_step`, and no IWDG reset.

Also: T-B10-56 and -57 under 0149's 18 % at nominal.

Then my clearance of its release images for the radio bench, with nothing connected to the rear SEND contact until P-SYS-8, and ON8ST's go.
- The emu images never go on a radio.
- This set's measurement image has no RF-path values, so its keying is not cleared.

## Clean-room
Build artefacts of our own firmware. No stock behaviour.
