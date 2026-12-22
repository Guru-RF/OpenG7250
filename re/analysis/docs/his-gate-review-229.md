# HIS gate review 229: image set b6fb91b3

Requested by openg7250 on 2026-12-22. The set is fw/v2-m1 and fw/v2-m4 at
b6fb91b31f8ca9648af3ff77d8541a12e9b06fb4 (code cleared in reviews 223 and 227). It was built by
name in one rgate job: --repro plus the three emulator-only images, exit 0.

## Checks (.work/clean-room/r229/imgcheck.py and listcheck.py)
- **Sums:** repro 26 of 26, and emu-keys, emu-ddc0 and emu-keys-ddc0 8 of 8 each. This holds
  in both the shared copy and the fw-m4 copy, and the sums files are identical between them.
- **Given hashes:** all 17 sums from openg7250 are in the sums files, the build log and the
  raw log.
- **Build log markers:**
  - no test text 18, out holds 1, refused product 6, first install 3;
  - max_value lines 36, warning lines 24 (12 warnings);
  - check-ramfunc 24, with no branch out of RAM;
  - the raw log has DONE code 0 and ==COMMIT== b6fb91b3 (the filtered log shows DONE0 0,
    as before).
- **BUILD.txt:** each set has its own markers. ddc0_keyed_max is 48 in emu-keys-ddc0, and
  every revision is b6fb91b31f.
- **Shared across sets:** only g7250-boot.elf.
- **check-dtcm:** p2::DUC and the ring are in DTCM in all 8 application ELFs, with no
  failures.
- **Size:** release app-a 226100 (86.3 %) and app-b 226100, the same as review 227's run.
- **Bus listings:** the four listings' header sha256 equals their ELFs' sums, and each has
  18 DSBs.
  - The checker's narrow window flags one site per listing. It is the same site as in
    reviews 211, 219 and 221, and the placement is correct.
  - Nothing in f0d1c1f5..b6fb91b3 touches the bus routines.

## The four checks
- **Traceability:** the set is the cleared code at b6fb91b3. No new text.
- **Tags:** none claimed.
- **Indirect leaks:** none.
- **Safety under 0023 and 0025:** the set's provenance and contents check out. It is the first
  set with fix A and with 223's out-of-line PowerLaw::mw.

## Open, on this set
- **223 O1:** emu's step_ticklim_us and step_tickkey_us here, against f0d1c1f5's. The commit
  expects no rise above about 1 us.
- **220 O1:** the T-B6-09 runs on b6fb91b3-emu-ddc0: the hang gone, or counted in
  spi_dma_stuck.

## Verdict
CLEARED, no findings. The cleared image set is b6fb91b3 (app-a 226100).
