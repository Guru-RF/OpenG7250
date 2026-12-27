# HIS gate review 429: the image set at 0cec9687 (j5)

Verdict: **CLEARED for the emulator**, no findings. Use it for the j5 reruns now.

**Not yet cleared for radio keying.** That clearance waits on the runs listed at the end. Until it is given, (g) stands: no radio keying with any image.

## Source
- fw/v2-m4 = fw/v2-m1 = 0cec9687, cleared in 426.
- cd323efe (set 397) is an ancestor. The set carries 76da49d8, 988fc4f1, 96ac206e, 5886a726 and 0cec9687 over it, all within cleared ranges (410, 426).
- Two rgate jobs, set and meas, both show `==COMMIT== 0cec96871abc9585fba8a47e789658580bf384cd` and "rgate: ended DONE code 0".
- rustc 1.100.1, --repro.

## Checks I ran myself
- **Sums recomputed** with hashlib, every file, in both folders.
  - The shared image folder: repro 26, emu-keys 8, emu-ddc0 8, emu-keys-ddc0 8, measurement 7 + 8.
  - fw-m4's own folder: the same counts, plus meas-release-check 26.
  - 0 bad.
  - meas-release-check's SHA256SUMS is byte-identical to repro's, so the measurement job's release out/ equals the repro build.
- **BUILD.txt markers**, all five with revision 0cec96871a:

  | Folder | build_pwr2 | build_prf3 | measurement_build |
  |---|---|---|---|
  | repro | false | none | absent |
  | emu-ddc0 | false | none | absent |
  | emu-keys | true | mode1 | absent |
  | emu-keys-ddc0 | true | mode1 | absent |
  | measurement | false | none | true |

  The emu-keys BUILD.txt heads itself "never a release, never on a radio".
- **DTCM:** 16 lines in the set log and 8 in the meas log.
- **Bus listings:** each of the four (emu-ddc0 and emu-keys-ddc0, apps a and b) carries its ELF's sha256 in its header. bus_listing_check re-run by me: 4 of 4, 18 DSBs each, OK.
- **check-safe-margin**, set log: 57 bound lines, all at or under their 20 µs limit, no failure word.
  - Boot safe state: 17.6 µs.
  - Fault path: 1202 cycles = 18.8 µs at 64 MHz, the same for HardFault, MemoryManagement, BusFault and UsageFault, in boot and in each application.
  - That is the 18.8 µs expected from 988fc4f1.
  - The premise line (64 MHz HSI at the first instruction; the bootloader's clock is not known, HIS 10) is unchanged.
- **Flash** from size.txt:

  | Image | App A | App B | Note |
  |---|---|---|---|
  | release | 224876 | 224908 | 85.8 % |
  | emu-keys | 233204 | 233236 | |
  | emu-ddc0 | 234156 | 234188 | |
  | emu-keys-ddc0 | 242580 | 242580 | 92.5 %, WARN |
  | measurement | 232172 | 232140 | |
  | boot | 33936 | | |

  The emu-keys-ddc0 WARN is an emulator-only image, as before. It is noted, not a finding.

## Radio-keying clearance: what it waits on
These are the conditions of the keying stop (g), j5 to j6, as sent to openg7250 on 27 Dec.
1. The full T-A3-81 on 0cec9687-emu-keys, with tb at eb91dab3, store hooks and key.log answers kept.
   - The row passes.
   - Order SEND before PA10 before chain A in every trial, with none before RF gone.
   - h4 0, including the row end. Item 4: 0 problems. h5: 0 flags.
2. (a), from arrival: per KT (500 and 100), every trial judged, with 0 unjudged, and RF off within KT to KT + 10 ms of the last taken datagram. The minimum and maximum reported.
3. (b), j4: SEND minus the drive's 0 at or above `t_rf_off` in every trial, with the minimum reported.
4. T-A3-13 complete. i4's seven hot-switch rows with 0 early chain A.
5. Run logs and the probe in emu's .private, named with the image id and this set's sums.
6. ON8ST's word (j6).

**What would be cleared.** The release images (repro, with the FPGA's RF-off write live), for keying on the radio bench only, under its rules: the HackRF behind the attenuator, the dummy load, the least power needed.

**Never on a radio:** the emu-keys, emu-ddc0, emu-keys-ddc0 and measurement images.

**Still never key:** 660a2a4e and every image before 306f8e5d.

## Clean-room
Build artefacts and our own firmware's numbers. No stock behaviour.
