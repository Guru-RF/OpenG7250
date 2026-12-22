# HIS gate review 259: image set eec20e76

Requested by openg7250 on 2026-12-22. The set is fw/v2-m1 and fw/v2-m4 at
eec20e76055da1ea23214b28b89f1e55a6e29517 (code cleared in reviews 254 and 257 on top of 249's
set). It carries 8b798c0d's content plus faaee627 (test only) and eec20e76 (0149's levers (iii)
and (iv)). It was built by name in one rgate
job: --repro plus the three emulator-only images, exit 0.

## Checks (.work/clean-room/r259/imgcheck.py and listcheck.py)
- **Sums:** repro 26 of 26, and emu-keys, emu-ddc0 and emu-keys-ddc0 8 of 8 each. This holds
  in both the shared copy and the fw-m4 copy, and the sums files are identical between them.
- **Given hashes:** all 17 sums from openg7250 are in the sums files, the build log and the
  raw log.
- **Build log markers:**
  - no test text 18, out holds 1, refused product 6, first install 3;
  - max_value lines 36, warning lines 24 (12 warnings);
  - check-ramfunc 24, with no branch out of RAM;
  - the raw log has DONE code 0 and ==COMMIT== eec20e76 (the filtered log shows DONE0 0, as
    before).
- **BUILD.txt:** each set has its own markers. ddc0_keyed_max is 48 in emu-keys-ddc0, and
  every revision is eec20e7605.
- **Shared across sets:** only g7250-boot.elf.
- **check-dtcm:** p2::DUC and the ring are in DTCM in all 8 application ELFs, with no
  failures.
- **Size:** release app-a 228972 (87.3 %) and app-b 228972, the same as review 257's run.
- **Bus listings:** the four listings' header sha256 equals their ELFs' sums, and each has
  18 DSBs.
  - The checker's narrow window flags one site per listing. It is the same correct site as in
    reviews 211 to 249: the ODR read-back (+20), `it ne`, `movne.w`, `movs r4,#0`, the DSB and the
    add chain. It now sits at instruction 177, not 182, with other registers, because Bus::command
    lost its search (review 257).
  - The bus cycles are unchanged. Bus::command only lost the forbidden-command search (review 257).

## The four checks
- **Traceability:** the set is the cleared code at eec20e76. No new text.
- **Tags:** none claimed.
- **Indirect leaks:** none.
- **Safety under 0023 and 0025:** the set's provenance and contents check out. It is the set for the next count:
  spec's 96 ksps without loss and T-B6-09's 18 % hold from eec20e76 on (review 258).

## Open, on this set
- **T-B5-22's reference-model case:** no bus cycle across flash work with the gate open.
- **242's emulator evidence:** T-B10-43 to -46 mark and space error, and tx_path's reaction rows
  (emu's TIM7 model).
- **238 N1:** the T-B6-09 runs on eec20e76-emu-ddc0 and -emu-keys-ddc0. Either no hang, or
  drdy_shed counted. A hang with drdy_shed 0 points inside one service.
- **T-A3-82:** on emu's TIM6 model (cpu.stall).

## Verdict
CLEARED, no findings. The cleared image set is eec20e76 (app-a 228972).
