# HIS gate review 221: image set f0d1c1f5

Requested by openg7250 on 2026-12-21. The set is fw/v2-m1 and fw/v2-m4 at
f0d1c1f5839c7c2f3460e742e734b831857bca62 (cleared in review 220). It was built by name in one
rgate job: --repro plus the three emulator-only images, exit 0.

## Checks (.work/clean-room/r221/imgcheck.py and listcheck.py)
- **Sums:** repro 26 of 26, and emu-keys, emu-ddc0 and emu-keys-ddc0 8 of 8 each. This holds
  in both the shared copy and the fw-m4 copy, and the sums files are identical between them.
- **Given hashes:** all 17 sums from openg7250 are in the sums files, the build log and the
  raw log.
- **Build log markers:**
  - no test text 18, out holds 1, refused product 6, first install 3;
  - max_value lines 36, warning lines 24 (12 warnings);
  - check-ramfunc 24, with no branch out of RAM;
  - the raw log has DONE code 0 and ==COMMIT== f0d1c1f5 (the filtered log shows DONE0 0,
    as before).
- **BUILD.txt:** each set has its own markers. ddc0_keyed_max is 48 in emu-keys-ddc0, and
  every revision is f0d1c1f583.
- **Shared across sets:** only g7250-boot.elf.
- **check-dtcm:** p2::DUC and the ring are in DTCM in all 8 application ELFs, with no
  failures.
- **Size:** release app-a 229828 (87.7 %) and app-b 229844, the same as the review 220 run.
- **Bus listings:** the four listings' header sha256 equals their ELFs' sums, and each has
  18 DSBs.
  - The checker's narrow window flags one site per listing. It is the same site as in
    reviews 211 and 219, and the placement is correct.
  - f0d1c1f5 changes net.rs, ddc.rs, mgmt.rs and tests only, so the bus routines are as
    cleared before.

## The four checks
- **Traceability:** the set is the cleared code at f0d1c1f5. No new text.
- **Tags:** none claimed.
- **Indirect leaks:** none.
- **Safety under 0023 and 0025:** the set's provenance and contents check out. Review 220's
  O1 and O2 stay with fw-m4 and emu.

## Verdict
CLEARED, no findings. The cleared image set is f0d1c1f5 (app-a 229828).
