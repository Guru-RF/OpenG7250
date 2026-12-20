# HIS gate review 200: image set dd75b1e3

Requested by openg7250, 2026-12-20. Commit dd75b1e3 (fw/v2-m1 and fw/v2-m4), cleared in review 199.
One build.sh --repro run with the three emulator-only images, built on rgate. Cleared HIS base:
his/next 4333c01a.

## Checks

- Sums: in both the shared images folder and fw-m4's, repro SHA256SUMS 26 of 26 OK, and
  emu-keys, emu-ddc0 and emu-keys-ddc0 EMU-SHA256SUMS 8 of 8 OK each. The sums files are
  identical in both copies.
- The 17 hashes openg7250 gave are all in the sums files, in build-dd75b1e3-set.log and in
  rgate-image-dd75b1e3-set.raw.
- Logs (the .raw and the build log):
  - "no test text" x18;
  - "out/ holds exactly what SHA256SUMS lists" x1;
  - "is refused as a product image" x6;
  - "marked a test image and refused for a first install" x3;
  - 24 warning lines, the known 12 max_value warnings;
  - check-ramfunc 24 lines, all "no branch out of RAM";
  - the .raw: "rgate: ended DONE code 0" and ==COMMIT== dd75b1e38e54e7429a8eb630c33577eda26076f9.
- Review 196 O1: check-dtcm shows "p2::DUC in DTCM at 0x20000000, 30160 bytes" 8 times, for app-a
  and app-b of each of the four sets, with rx::RING in DTCM beside it 8 times, and no FAIL. O1
  is closed.
- BUILD.txt (in each folder): revision dd75b1e38e in all four.
  - repro: build_prf3 none.
  - emu-keys: emu_keys_build true, build_prf3 mode1.
  - emu-ddc0: emu_ddc0_build true, build_prf3 none.
  - emu-keys-ddc0: both emu markers, ddc0_keyed_max 48, build_prf3 mode1.
- Only g7250-boot.elf is shared between the sets.
- size.txt, slot A: 227700 (86.9 %), 235172 (89.7 %), 236580 (90.2 %), 244036 (93.1 %), the same
  as the request. AXI RAM is 57.9 to 58.1 % in all four (it was 94 % at 1594966a).

## Verdict

CLEARED, no findings. The dd75b1e3 set may be used with emu e4c933ee for the rerun and the count.
The count should carry review 193 O1 (UPDATE_VERIFY time against 697 ms) and review 194 O1 and O2
(T-A1-94's two reply-to-reset times against 100 ms, and the console ring's fill at the flush).
