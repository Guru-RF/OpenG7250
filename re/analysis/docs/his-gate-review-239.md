# HIS gate review 239: image set 69daadda

Requested by openg7250 on 2026-12-22. The set is fw/v2-m1 and fw/v2-m4 at
69daadda2821fecb85833f746074f8b4be2d3368 (code cleared in reviews 231, 232, 234 and 238). It
carries 0148 (c), the T-B10-51 fix, the KH1 fix and DL1. It was built by name in one rgate
job: --repro plus the three emulator-only images, exit 0.

## Checks (.work/clean-room/r239/imgcheck.py and listcheck.py)
- **Sums:** repro 26 of 26, and emu-keys, emu-ddc0 and emu-keys-ddc0 8 of 8 each. This holds
  in both the shared copy and the fw-m4 copy, and the sums files are identical between them.
- **Given hashes:** all 17 sums from openg7250 are in the sums files, the build log and the
  raw log.
- **Build log markers:**
  - no test text 18, out holds 1, refused product 6, first install 3;
  - max_value lines 36, warning lines 24 (12 warnings);
  - check-ramfunc 24, with no branch out of RAM;
  - the raw log has DONE code 0 and ==COMMIT== 69daadda (the filtered log shows DONE0 0, as
    before).
- **BUILD.txt:** each set has its own markers. ddc0_keyed_max is 48 in emu-keys-ddc0, and
  every revision is 69daadda28.
- **Shared across sets:** only g7250-boot.elf.
- **check-dtcm:** p2::DUC and the ring are in DTCM in all 8 application ELFs, with no
  failures.
- **Size:** release app-a 227756 (86.9 %) and app-b 227788, the same as review 238's run.
- **Bus listings:** the four listings' header sha256 equals their ELFs' sums, and each has
  18 DSBs.
  - The checker's narrow window flags one site per listing. It is the same correct site as in
    reviews 211 to 229.
  - No bus file changed in b6fb91b3..69daadda; DL1's budget check sits before the bus reads.

## The four checks
- **Traceability:** the set is the cleared code at 69daadda. No new text.
- **Tags:** none claimed.
- **Indirect leaks:** none.
- **Safety under 0023 and 0025:** the set's provenance and contents check out. It is the first
  set with the KH1 backstop above DRDY and the DL1 guard.

## Open, on this set
- **238 N1:** the T-B6-09 runs on 69daadda-emu-ddc0 and -emu-keys-ddc0. Either no hang, or
  drdy_shed counted. A hang with drdy_shed 0 points inside one service.
- **T-A3-82:** on emu's TIM6 model (cpu.stall).

## Verdict
CLEARED, no findings. The cleared image set is 69daadda (app-a 227756).
