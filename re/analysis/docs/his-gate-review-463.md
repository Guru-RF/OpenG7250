# HIS gate review 463: the image set at 08e38ede (the new keying candidate)

Verdict: **CLEARED for the emulator**, no findings. Use it for the j5 list plus T-B10-51.

**Not yet cleared for radio keying.** That waits on the runs below and ON8ST's go for this set. Until then no set is cleared for keying (453).

## Source
- fw/v2-m4 08e38ede (462): ad40e16e's 0153 (a), plus the T-B10-51 (2) fix.
- Two rgate jobs (set, meas), both `==COMMIT== 08e38ede335229fc5de804621e6523797222324d`, DONE code 0.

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
- **BUILD.txt markers,** all five with revision 08e38ede33:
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
  | release | 225036 | 225068 | under ef9bbf45 |
  | emu-keys | 233460 | 233492 | |
  | emu-ddc0 | 234316 | 234316 | |
  | emu-keys-ddc0 | 242820 | 242820 | 92.6 %, WARN, emulator only |
  | measurement | 232332 | 232300 | |
  | boot | 33936 | | |

## What radio-keying clearance of this set waits on
The list from 449, with T-B10-51 added (453), on this set's emu-keys image with **tb at ce7c0f6d or later** (cleared), store hooks, key.log answers kept, logs in emu's .private with this set's sums:
1. **The full T-A3-81** as in 440:
   - a pass;
   - order in every trial, none before RF gone;
   - h4, item 4 and h5 0;
   - (a) from arrival, KT 500 and KT 100, 0 unjudged, within KT to KT + 10;
   - SEND at or above `t_rf_off` in every trial, with the minimum reported.
2. **T-A3-76:** a pass, with the lag check's "J of M unkeys", J > 0, the latest at most `t_step`.
3. **T-B10-32:** a pass, with the `t_step` floor.
4. **T-B10-51: a pass** (at ce7c0f6d a pass means every case judged: (1) to (4) and PTT), and **case (2) repeated at least 100 times** with store hooks: 0 elements and 0 RF after a release in the settle.
5. **T-A3-13** complete, and the seven i4 rows with 0 early chain A.
6. **The counted run's keying rows** on this set (or on a set of the same code) with no keying fail. ON8ST tied the go to a count without new keying faults.

Then my clearance of its release images for the radio bench, and ON8ST's go for this set.
- The emu images never go on a radio.
- This set's measurement image has no RF-path values, so its keying is not cleared.

## Clean-room
Build artefacts of our own firmware. No stock behaviour.
