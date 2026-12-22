# HIS gate review 243: image set 78191b7b

Requested by openg7250 on 2026-12-22. The set is fw/v2-m1 and fw/v2-m4 at
78191b7b89e25558274b2a174ec1d316f8a56830 (code cleared in reviews 240 and 242 on top of 239's set).
It carries 69daadda's content plus the TIM7 keyer and the per-roll NVIC read-back. It was built by name in one rgate
job: --repro plus the three emulator-only images, exit 0.

## Checks (.work/clean-room/r243/imgcheck.py and listcheck.py)
- **Sums:** repro 26 of 26, and emu-keys, emu-ddc0 and emu-keys-ddc0 8 of 8 each. This holds
  in both the shared copy and the fw-m4 copy, and the sums files are identical between them.
- **Given hashes:** all 17 sums from openg7250 are in the sums files, the build log and the
  raw log.
- **Build log markers:**
  - no test text 18, out holds 1, refused product 6, first install 3;
  - max_value lines 36, warning lines 24 (12 warnings);
  - check-ramfunc 24, with no branch out of RAM;
  - the raw log has DONE code 0 and ==COMMIT== 78191b7b (the filtered log shows DONE0 0, as
    before).
- **BUILD.txt:** each set has its own markers. ddc0_keyed_max is 48 in emu-keys-ddc0, and
  every revision is 78191b7b89.
- **Shared across sets:** only g7250-boot.elf.
- **check-dtcm:** p2::DUC and the ring are in DTCM in all 8 application ELFs, with no
  failures.
- **Size:** release app-a 229292 (87.5 %) and app-b 229292, the same as review 242's run.
- **Bus listings:** the four listings' header sha256 equals their ELFs' sums, and each has
  18 DSBs.
  - The checker's narrow window flags one site per listing. It is the same correct site as in
    reviews 211 to 239.
  - No bus file changed in b6fb91b3..78191b7b; DL1's budget check sits before the bus reads.

## The four checks
- **Traceability:** the set is the cleared code at 78191b7b. No new text.
- **Tags:** none claimed.
- **Indirect leaks:** none.
- **Safety under 0023 and 0025:** the set's provenance and contents check out. It is the first
  set with the TIM7 keyer.

## Open, on this set
- **242's emulator evidence:** T-B10-43 to -46 mark and space error, and tx_path's reaction rows
  (emu's TIM7 model).
- **238 N1:** the T-B6-09 runs on 78191b7b-emu-ddc0 and -emu-keys-ddc0. Either no hang, or
  drdy_shed counted. A hang with drdy_shed 0 points inside one service.
- **T-A3-82:** on emu's TIM6 model (cpu.stall).

## Verdict
CLEARED, no findings. The cleared image set is 78191b7b (app-a 229292).
