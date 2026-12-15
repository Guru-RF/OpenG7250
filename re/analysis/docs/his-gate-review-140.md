# HIS gate review 140: fw/v2-m4 5e81fa58..438ef563 and images 438ef563-repro, -emu-keys, -emu-ddc0

Date: 2026-12-15. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The range starts at the cleared head m4 5e81fa58 (review 136), so there is no gap. On origin,
fw/v2-m4 = 438ef563. `git log 438ef563 ^5e81fa58 ^96080ad3 ^7b918c61` lists two commits, both by
on8st:

### da2d9506: merge of fw/v2-m3 96080ad3 into m4

- The parents are 5e81fa58 and 96080ad3, both cleared heads (reviews 136 and 133).
- `git show --remerge-diff` shows one conflict, in forbidden.rs. The resolution keeps both tests
  whole:
  - m4's every_ddc0_slot_is_one_packet_..., closed by its own brace;
  - m3's takeover test and every_check_of_1027_also_reads_1029_....
- There are no conflict markers in the tree.

### 438ef563: read bounds per spec bca3978f (net.rs, p2.rs, ddc.rs, forbidden.rs, new radio tests/read_bounds.rs; +231 -44)

- read_hp (m3's) is now the only check: 1027, then 1029 one datagram at a time with 1027 after
  each. read_duc is gone.
- The DDC0 slot is taken out of P2::tick. It runs only after a check that found 1027 and 1029
  empty, and a check follows it.
- Compile-time budget at SPI_HZ 16 MHz:

  | Part | µs |
  |---|---|
  | One DDC0 packet | 794 |
  | One 1027 read (HP_BYTES_USED) | 239 |
  | One 1029 read | 788 |
  | Four checks (2 × CHIP_ACCESS_US each) | 80 |
  | Total | 1901, under READ_BOUND_US 2000 |

- The assertion is left out of the emu-keys build. That build reads the whole High Priority packet
  for its simulated P-RF-4 and runs no DDC0, since its FPGA gate is closed. A real P-RF-4 build
  would fail the assertion and need the rule looked at again.
- read_bounds.rs models the 1 ms worst cases on the host.

**Traceability.**
- SPI_HZ 16 MHz and CHIP_ACCESS_US are the firmware's own, cited to HIS 40's 17 MHz bound (review
  136). The headers and register names are HIS 40.
- The 2 ms bound, with the read included, is spec bca3978f (review 137), 0054 and 0141.
- P-RF-4 appears only as the emu-keys build's simulated value. No stock value appears.

**Full line.** g7250-fw-m4 .work/logs/rgate-test-438ef563.log names 438ef563. It shows 237 "test
result: ok" lines, 0 FAILED and FULL-LINE-OK.

## Images

Build logs:

- g7250-fw-m4 .work/logs/build-438ef563-set.log, with the hashes, "no test text" ×17 and "out/
  holds exactly what SHA256SUMS lists";
- rgate-image-438ef563-set.raw, which names 438ef563 and has "rgate: ended DONE code 0". The end
  marker is in the raw file, the same split as 5a33f2a7 in review 110.

| Image | BUILD.txt | Sums | Hashes in build log | Note beside the folder |
|---|---|---|---|---|
| 438ef563-repro | build_prf3 none, revision 438ef563c9, repro yes | SHA256SUMS 24 of 24 OK | 24 of 24 | present |
| 438ef563-emu-keys | emu_keys_build true, build_prf3 mode1, revision 438ef563c9, repro yes | EMU-SHA256SUMS 8 of 8 OK | 8 of 8 | present |
| 438ef563-emu-ddc0 | emu_ddc0_build true, build_prf3 none, revision 438ef563c9, repro yes | EMU-SHA256SUMS 8 of 8 OK | 8 of 8 | present |

The sums match openg7250's own check (24, 8 and 8).

## Verdict

CLEARED, no findings. The images 438ef563-repro, 438ef563-emu-keys and 438ef563-emu-ddc0 are
cleared by id, and may be used for the count. The cleared head is now fw/v2-m4 438ef563. When m1
fast-forwards to it, the cleared m1 head is 438ef563 too.

Still open: review 138 N1 (the emu half), and the watch item on bus.load and 0142.
