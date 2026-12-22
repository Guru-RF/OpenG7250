# HIS gate review 263: image set 6d5b7890 with the measurement image

Requested by openg7250 on 2026-12-22. The set is fw/v2-m1 and fw/v2-m4 at
6d5b7890265ca3d4ce36cb761652ca8cc6fd3c8c (code cleared in review 261 on top of 259's set). It
carries eec20e76's content plus the EXTI mask, so the irq-priority fault is gone and the keyed
rows can arm. It was built by name in one rgate
job: --repro plus the three emulator-only images, exit 0.

## Checks (.work/clean-room/r263/imgcheck.py and listcheck.py)
- **Sums:** repro 26 of 26, and emu-keys, emu-ddc0 and emu-keys-ddc0 8 of 8 each. This holds
  in both the shared copy and the fw-m4 copy, and the sums files are identical between them.
- **Given hashes:** all 17 sums from openg7250 are in the sums files, the build log and the
  raw log.
- **Build log markers:**
  - no test text 18, out holds 1, refused product 6, first install 3;
  - max_value lines 36, warning lines 24 (12 warnings);
  - check-ramfunc 24, with no branch out of RAM;
  - the raw log has DONE code 0 and ==COMMIT== 6d5b7890 (the filtered log shows DONE0 0, as
    before).
- **BUILD.txt:** each set has its own markers. ddc0_keyed_max is 48 in emu-keys-ddc0, and
  every revision is 6d5b789026.
- **Shared across sets:** only g7250-boot.elf.
- **check-dtcm:** p2::DUC and the ring are in DTCM in all 8 application ELFs, with no
  failures.
- **Size:** release app-a 229004 (87.4 %), the same as review 261's run.
- **Bus listings:** the four listings' header sha256 equals their ELFs' sums, and each has
  18 DSBs.
  - The checker's narrow window flags one site per listing. It is the same correct site as in
    reviews 211 to 259: the ODR read-back (+20), `it ne`, `movne.w`, `movs r4,#0`, the DSB and the
    add chain. It sits at instruction 177, as in review 259.
  - The bus routines are as at eec20e76 (review 259).

## The measurement image (6d5b7890-measurement)
- Built in its own rgate job with build.sh --repro --measurement-image. fw-m4 disclosed that
  it first ran beside the set job and failed at once on the shared fixed build path. It was
  rerun alone: exit 0, "rgate: ended DONE code 0", ==COMMIT== 6d5b7890.
- **Sums:** SHA256SUMS gives 7 of 7 in the shared copy, and the fw-m4 copy's sums file is
  identical. Both given hashes are in it: app-a.bin ab55c416..., app-b.bin b4321523....
- **Same release:** the job compared its own release out/ with the set's repro and found it
  identical (imgmeas-6d5b7890.out). Its g7250-boot.elf has the same sum as the repro set's.
- **BUILD.txt:**
  - the header reads "G7250 MEASUREMENT images (0105, 0123): never a release; flash over SWD
    only, never as an update";
  - the markers are measurement_build: true and build_prf3: none;
  - commit 6d5b7890.
- **Size:** app-a 235084 (89.7 %) and app-b 235052. Over the 88 % mark, but it is not a
  release image, and it carries the measurement code that no release contains.
- **Warning lines:** 20 in its raw log, from its own builds. Each is the same embassy-stm32
  max_value deprecation as in the set.

## The four checks
- **Traceability:** the set is the cleared code at 6d5b7890. No new text.
- **Tags:** none claimed.
- **Indirect leaks:** none.
- **Safety under 0023 and 0025:** the set's provenance and contents check out. It is the set for the count. With
  the EXTI mask in, the keyed rows can arm. The measurement image is never a release and is
  flashed only over SWD (0105, 0123).

## Open, on this set
- **The keyed rows**, which can now arm (review 261).
- **T-B5-22's reference-model case:** no bus cycle across flash work with the gate open.
- **242's emulator evidence:** T-B10-43 to -46 mark and space error, and tx_path's reaction rows
  (emu's TIM7 model).
- **238 N1:** the T-B6-09 runs on 6d5b7890-emu-ddc0 and -emu-keys-ddc0. Either no hang, or
  drdy_shed counted. A hang with drdy_shed 0 points inside one service.
- **T-A3-82:** on emu's TIM6 model (cpu.stall).

## Verdict
CLEARED, no findings. The cleared image set is 6d5b7890 (app-a 229004), with its
measurement image.
