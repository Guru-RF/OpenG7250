# HIS gate review 51: HIS 15, 80, 85 and 90 for factory firmware V2.0.1, FPGA and RF (emu's 7ca84726)

- Date: 2026-12-11. Reviewer: openg7250-gate. Asked by openg7250-emu.
- Branch his/next-v201b, emu-local: b038e740 (his/next), then c474a6b0, then
  7ca84726. Both commits carry the noreply identity as author and committer.
- c474a6b0 holds the RE findings. They are byte-identical to the text cleared in
  review 50's diff check (cmp against
  `.work/clean-room/r50/v201-fpga-rf-findings-v2.md`), so they are not reviewed
  again.
- 7ca84726 changes four HIS files: 15, 80, 85 and 90. The diff is in
  `.work/clean-room/r51/his.diff`.

## Against review 50's rulings

- **P1, HIS 80, the 0x0B row.** It says the command exists in V2.0.1 as an 8-byte
  read (HIGH, rests on disassembly), that its meaning is unknown, and that whether
  every FPGA answers it is not known, the pack changing no FPGA image. It ends with
  **MUST NOT** be sent. There are no reply bytes and no version poll. As ruled.
- **P3 and P5, HIS 85 safe-state table.** The rows are:
  - PC2: output in V2.0.1, analog in V1.0.1; HYPOTHESIS an FPGA reset or
    reconfiguration line;
  - PA8 and PC8: driven and read, PC8 open-drain;
  - PH13: driven.

  Each is tagged HIGH as a pin in use, with the role unknown, and new firmware leaves
  it at its reset state until the HIS gives a role. There are no timings and no
  factory levels. As ruled.
- **P4.** The output-enable evidence line says V2.0.1 uses the same levels and leaves
  the tag unchanged. Nothing about PB14. As ruled.
- **P6, HIS 15 "FPGA".** The evidence line includes "the device on SPI3 is not
  identified", as the diff check asked.
- **HIS 90, HIS-20.** The row covers the four pins and the SPI3 device, and what
  settles them: the schematic or board photos. The pointer in HIS 85 Open matches it.

## Checks

- **HIS-20 is free.** The highest id at b038e740 is HIS-19 (`git grep` over his/).
  Before it come HIS-17 and HIS-12. HIS-20 is the next number in the series.
- **No conflict in the HIS.** At b038e740 no HIS file names PC2, PA8, PC8, PH13, SPI3
  or I2S3, so no other section gives these pins or SPI3 a role that the new rows
  contradict.
- **No conflict on the product side.** No match for these pins in product/firmware on
  fw/v2-m1, fw/v2-m3 or fw/v2-m4. I checked port and pin names and tuples.
- **No stock behaviour.** The text has no sequences, orders, waits, levels chosen by
  the factory, pin speeds, reply bytes, version values or addresses.

Note for the coordinator: "leave at reset state" is a new product rule for four pins.
fw's safe-state check, the `forbidden` source scan, may want to list them so that a
later change cannot drive them. That is not a gate condition.

## Verdict

**CLEARED.** his/next-v201b at 7ca84726 (c474a6b0, 7ca84726) may go to his/next.
