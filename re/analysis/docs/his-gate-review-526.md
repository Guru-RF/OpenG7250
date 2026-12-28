# HIS gate review 526: the image set at 987f7d80 (the keying candidate)

Verdict: **CLEARED for the emulator**, no findings. Use it for the keying runs and the count, which emu has started.

**Not yet cleared for radio keying.** That waits on 510's list plus item 7 on this set, and ON8ST's go.

## Source
- fw/v2-m4 = fw/v2-m1 = 987f7d80 (523: the CW fix 25000c39 and the lag fix 987f7d80).
- It carries over f43176d2 (521) those two commits.
- Two rgate jobs, set (my7a1epx) and measurement (my7a7cty), both `==COMMIT== 987f7d80f970b12fd6404ae28b1b665c6dcf9da0`, DONE code 0.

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
- **BUILD.txt markers,** all five with revision 987f7d80f9:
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
  | release | 224812 | 224812 | as 523's full lines |
  | emu-keys | 233268 | 233268 | |
  | emu-ddc0 | 234060 | 234060 | |
  | emu-keys-ddc0 | 242596 | 242596 | 92.5 %, WARN, emulator only |
  | measurement | 232060 | 232044 | |
  | boot | 33936 | | |

## What radio-keying clearance of this set waits on
On its emu-keys image, with tb at 0a5aab3f or later (61cadd2d now):
1. **The full T-A3-81,** as in 440.
2. **T-A3-76:** a pass, the lag check's J > 0 and the latest at most `t_step` (key.log's rf, or the DAC 0 + 50 µs).
3. **T-B10-32:** a pass, from the key to RF off. Only the model's zero-samples part is accepted.
4. **T-B10-51:** a pass with at least 100 planned repeats of case (2) clean, the break-in-clear PTT case per 2ba134a1, and at `p_rf2_recommand` 0.
5. **T-A3-13** complete, with no timing part beyond the read period, and the seven i4 rows with 0 early chain A.
6. **The keying-rows count on this set** with no keying fail.
7. **T-A3-11's break-in CW case** passing: no fault on a CW key into forward power, and RF_NOT_KEYED's blanking from the element's RF off.

Also: T-B10-56 and -57 back under 0149's 18 %.

Then my clearance of its release images for the radio bench, with nothing connected to the rear SEND contact until P-SYS-8, and ON8ST's go.
- The emu images never go on a radio.
- This set's measurement image has no RF-path values, so its keying is not cleared.

## Clean-room
Build artefacts of our own firmware. No stock behaviour.
