# HIS gate review 68: clean-room check (fw/v2-m3, fw/v2-m4, spec/draft, tb/v1.1, emu/bench)

- Date: 2026-12-13. Reviewer: openg7250-gate. Asked by openg7250, as additions to review 67.
- Base: his/next 40d38eb1.
- Ranges asked:
  - fw/v2-m3 ..1878dd3d;
  - fw/v2-m4 97f000b6..6da10fde;
  - spec/draft ..38640c0a;
  - tb/v1.1 ..12a44275;
  - emu/bench 397b7123..195e9617.
- Each range was checked from its last cleared head. The diffs are in
  `.work/clean-room/r68/`.

## Scope and gaps

| Branch | Cleared head | Gap | Checked |
|---|---|---|---|
| fw/v2-m3 | b0010f4e (review 67) | none | c9ef14cc, 1878dd3d |
| fw/v2-m4 | 151cae17 (review 66) | 2ea898dd, 97f000b6 | 151cae17..6da10fde: 2ea898dd, 97f000b6, 6da10fde |
| spec/draft | 344c6729 (review 67) | none | 38640c0a |
| tb/v1.1 | 132a720a (review 67) | none | 22d063a9, 46d9bbd6, 6ef2b779, 1e0101b1, 0f2b0e75, 2272bdf7, 56bfdbce, 12a44275 |
| emu/bench | none before; asked from 397b7123 | not applicable | 195e9617 |

## fw/v2-m3

- **c9ef14cc.** T-B10-27: the layout test pins p2.rs's compare of the mode class and the
  order of the register map's dispatch. This is product logic and a test.

## fw/v2-m4

- **2ea898dd, 97f000b6.** The destination-register guard is widened to every board and crate
  line. It covers the names DIPR and DPORT, their literal addresses 0x000C and 0x0010, and any
  socket register reached by a literal address. The doc names HIS-21 for the open question
  of whether the chip writes the destination itself.
  - The offsets are those of the W5500-type map (HIS 40, CH394DS1), already passed in
    review 66.
  - Sn_DMAC and the ARP result are datasheet terms.
- **6da10fde.** A clippy fix in `Packer::fill` (as_chunks). It does not touch hardware.

## spec/draft

- **38640c0a.** ON8ST accepted 0138 (a): a T3 at or below T2 or T1 lowers them in force. The
  text goes into Tables A3-2, B8-2 and M-3, with a T-A3-03 case. These are spec rules; there
  is no floor and no value. T3 and the others stay pending on HIS-11 and HIS-12.

## tb/v1.1

- **2272bdf7, 56bfdbce, 12a44275.** spec 7e4b018c (below SWR 1.0 is refused) in the reference
  model and T-B8-18. These are spec rules.
- **22d063a9, 46d9bbd6.** The reference model counts RF as commanded up to the last non-zero
  sample fed to the DUC. 192 samples per ms is the spec's DUC rate (B11.7). The T-A3-57
  underflow half follows from this. All of it is spec and model logic.
- **6ef2b779.** T-A3-70 and -76 work on the order of rf.log: relay moves, the key, t_rf_off
  and t_settle. Chain A bits 0–6 (the TX low-pass bank) are HIS 85, already in tb's
  testlist-format.
- **1e0101b1.** T-A3-01, row 13, forces PB14 through `gpio.force`. PB14 is the PA DAC RESET
  (HIS 85), already in Table A3-6b and T-A3-61.
- **0f2b0e75.** T-A3-47's stretched C-3 flash work uses `flash.delay` and `flash.timing`.
  These are fixture names, and 1.5 s against the 1 s watchdog is a test input.
- **The synced spec text.** Protocol 3 step 6 and the changelog say the plausible range comes
  "from the HIS (HIS-11)". This is spec 6924ce9c's wording, carried into tb's copy. Review
  66's remark R1 still applies, and openg7250 has acknowledged it. Nothing new.

## emu/bench (RE side)

- **195e9617.** The WFE wake self-test. It is own test scaffolding in
  `re/emu/firmware-tests/bench/`.
  - The pins and the command come from HIS 80: DRDY on PE10 (EXTI10, rising); CMD PE8 and
    STB PE9; the read command 0x04; about 48 kHz (MEDIUM).
  - The register addresses (GPIOE, SYSCFG EXTICR3, EXTI, DWT) are the STM32H7 reference
    manual's and ARM's.
  - Nothing is taken from stock firmware.
  - The result belongs to the emulator: it wakes a WFE sleeper on the edge, with no late
    wake in 40 000 edges. The commit keeps this in re/emu, and leaves the image's residual
    lateness to the radio rather than stating it as the H7's behaviour.
  - The harness change (renode_extra for self-tests) and the m1_smoke entry are tooling.

**Passes.** Nothing needs to go into the HIS.

## Verdict

**CLEARED.** All five ranges are cleared, with the gaps included, and there are no new
findings. Review 66's R1 carries over unchanged into tb's synced spec copy. Nothing goes
beyond his/next 40d38eb1 or comes from stock firmware, and the key FACTS are not touched.
