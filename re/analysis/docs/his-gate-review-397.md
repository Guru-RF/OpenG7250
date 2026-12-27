# HIS gate review 397: the image set cd323efe with the measurement image

Verdict: **CLEARED for emulator reruns only**, no findings. **Not for radio keying** ((g), release notes section 6). 387 N1 is closed: check-safe-margin read from the build log.

Requested by openg7250 on 2026-12-27. fw/v2-m4 and fw/v2-m1 are both at cd323efe.
- The source is cleared: cd323efe and its three before it in 394, and the rest through 389.
- It includes 253cc532's temporary measurement, to be reverted after emu's count.
- The copies checked are the shared image folder's set and fw-m4's own copies, including meas-release-check.
- The logs are build-cd323efe-set.log and build-cd323efe-meas.log.

## Sums
- I recomputed every file against its sums file with my own script:
  - repro, SHA256SUMS: 26 of 26;
  - meas-release-check (fw-m4's copy), SHA256SUMS: 26 of 26;
  - measurement: SHA256SUMS 7 of 7, and EMU-SHA256SUMS 8 of 8;
  - emu-keys, emu-ddc0 and emu-keys-ddc0, EMU-SHA256SUMS: 8 of 8 each.
- The measurement job's release output SHA256SUMS equals repro's byte for byte, and the shared repro equals fw-m4's.

## BUILD.txt
- All five folders read revision cd323efe4f.
- build_pwr2 is true and build_prf3 mode1 only in emu-keys and emu-keys-ddc0.
- measurement_build: true appears only in measurement.
- Both rgate jobs report ==COMMIT== cd323efe and "DONE code 0" (5 and 6 minutes).

## DTCM, the bus listing, sizes
- **DTCM:** 16 placement lines in the set log and 8 in the measurement log, covering all 8 application ELFs.
- **The bus listing.** Each of the four listings' headers carries its ELF's sha256, which I recomputed. I re-ran bus_listing_check.py on the four: OK, 18 dsb each, the cycle order 7 times.
- **Flash:**

  | Image | Slot A | Slot B |
  |---|---|---|
  | release | 225580 | 225612 (86.1 %, 253cc532 included) |
  | measurement | 232572 | 232540 (88.7 %) |
  | emu-keys | 233332 | 233332 (89.0 %) |
  | emu-ddc0 | 234908 | 234908 (89.6 %) |
  | emu-keys-ddc0 | 242676 | 242708 (92.6 %, WARN) |

  boot.elf is 33968 bytes.

## 387 N1: check-safe-margin, read in the set's build log
- **Premise, as before:** the CPU at 64 MHz at the first instruction (HSI). The vendor bootloader's clock at the jump is not known ([HIS] HIS 10, F1-Q4), and a slower clock scales every bound.
- **57 lines "limit 20 µs", none failing.** The bounds: 15.8 µs once, 17.6 µs (the boot safe state, unchanged) four times, 18.5 µs once, and 19.0 µs on 52 lines. The 19.0 µs lines are the fault paths (HardFault, MemoryManagement, BusFault, UsageFault) in each ELF.
- **The fault path is now 19.0 µs,** against 18.8 on 07d02618: one flash word more, from 90edbd24's reordered RESET_PLAN. That leaves 1.0 µs of margin under the 20 µs of A3.6 "Unexpected stop".
- It passes. openg7250 has given fw-m4 the go to bring it back under 18.8 µs, which I support: 1 µs is thin while the premise's clock is open.

## Clean-room
Nothing new to scan. The source is cleared. Building an image set adds no hardware fact and no stock item.

## The restriction
- This set is for emu's reruns: the seven rows and T-A3-81, write-logged.
- It must show no chain A change between RF off and RF gone (i4), and tb's h5 must be in, before (g) can be lifted.
- It must not key a radio meanwhile.
