# HIS gate review 445: the image set at 3174ca94 (0153 (a))

Verdict: **CLEARED for the emulator only**, no findings. Use it for emu's 0153 reruns.

**Not for radio keying,** for two reasons:
- 3174ca94's code stands under 441 F1: the T-A3-76 test does not yet judge the `t_step` duty.
- A set for later keying comes at 9c7c45fe or later, and needs its own set check and keying clearance.

## Source
- fw/v2-m4 3174ca94, the first commit of 441's range. Its product code is reviewed in 441, with no findings in it.
- Two rgate jobs (set, meas), both `==COMMIT== 3174ca94612503f78d33aae2cc98f54cd245f52b`, DONE code 0.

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
- **BUILD.txt markers,** all five with revision 3174ca9461:
  - build_pwr2 true and build_prf3 mode1 only in emu-keys and emu-keys-ddc0;
  - measurement_build only in measurement;
  - repro and emu-ddc0 with false and none.
- **DTCM:** 16 lines in the set log and 8 in the meas log.
- **Bus listings:** all four carry their ELF's sha256 in the header. bus_listing_check re-run by me: 4 of 4, 18 DSBs each, OK.
- **check-safe-margin**, set log: 57 bound lines, none over its 20 µs limit.
  - The boot safe state is 17.6 µs, and the fault path is 18.8 µs in every image.
  - The f1 image's safe state reads 15.8 µs. That line is also in 0cec9687's log; my 429 summary did not list it, and nothing changed.
- **Flash** (size.txt):

  | Image | App A | App B | Note |
  |---|---|---|---|
  | release | 225100 | 225100 | 85.9 % |
  | emu-keys | 233428 | 233428 | |
  | emu-ddc0 | 234380 | 234380 | |
  | emu-keys-ddc0 | 242772 | 242804 | 92.6 %, WARN, emulator only, noted |
  | measurement | 232380 | 232380 | |

## Clean-room
Build artefacts of our own firmware. No stock behaviour.
