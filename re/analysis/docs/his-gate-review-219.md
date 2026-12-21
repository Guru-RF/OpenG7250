# HIS gate review 219: image set 3556edf9

Requested by openg7250 on 2026-12-21. The set is fw/v2-m1 and fw/v2-m4 at
3556edf99aecf211f7e84fd8b17d4855bc0a291a (cleared in review 216). It was built in one rgate
job: --repro plus the three emulator-only images, exit 0. The job built from a bundle of
HEAD because rgate's named refs failed. ==COMMIT== and all four BUILD.txt files carry the
full id.

## Checks (.work/clean-room/r219/imgcheck.py and listcheck.py)
- **Sums:** repro 26 of 26, and emu-keys, emu-ddc0 and emu-keys-ddc0 8 of 8 each. This holds
  in both the shared copy and the fw-m4 copy, and the sums files are identical between them.
- **Given hashes:** all 17 sums from openg7250 are in the sums files, the build log and the
  raw log.
- **Build log markers:**
  - no test text 18, out holds 1, refused product 6, first install 3;
  - max_value lines 36, warning lines 24 (12 warnings);
  - check-ramfunc 24, with no branch out of RAM;
  - the raw log has DONE code 0 and ==COMMIT== 3556edf9 (the filtered log shows DONE0 0,
    as before).
- **BUILD.txt:** each set has its own markers. build_prf3 is none or mode1,
  emu_keys_build and emu_ddc0_build are set where they belong, ddc0_keyed_max is 48 in
  emu-keys-ddc0, and every revision is 3556edf99a.
- **Shared across sets:** only g7250-boot.elf.
- **check-dtcm:** p2::DUC and the ring are in DTCM in all 8 application ELFs, with no
  failures.
- **Size:** release app-a 228932 (87.3 %) and app-b 228964, the same as the review 216 run.
  The emulator-only images are 90.2 to 93.7 % and carry the usual WARN; none ships.
- **Bus listings:** the four listings' header sha256 equals their ELFs' sums, and each has
  18 DSBs.
  - The checker's 4-instruction window flags one site per listing. It is the same site as in
    review 211: the read-back of ODR (+20), then `it ne`, `movne.w`, `movs r4,#0`, the DSB
    and the add chain. The placement is correct.
  - No bus file changed in 943d0290..3556edf9, so the bus routines are as cleared before.

## The four checks
- **Traceability:** the set is the cleared code at 3556edf9. No new text.
- **Tags:** none claimed.
- **Indirect leaks:** none.
- **Safety under 0023 and 0025:** the set's provenance and contents check out. On the note:
  emu's T-B6-09 rerun hung 943d0290 in an SPI6 wait loop and ended in a watchdog reset. This
  set has the same loops. fw-m4's bound on them comes as its own review. The watchdog reset is
  the safe outcome, so this set is cleared as built and the bound is tracked there.

## Verdict
CLEARED, no findings. The cleared image set is 3556edf9 (app-a 228932).
