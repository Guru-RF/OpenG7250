# HIS gate review 271: the dedd9601 measurement folder's emulator files

Requested by openg7250 on 2026-12-23. This is an addition to the measurement folder cleared in
review 269, so that emu's runner can boot that image.

## What was added
- **merged-measurement.elf:** sha256 ffc6a8c7e29ddd563167bc63ce8ebca6de33163ecce537ba06c161b174c9e4ef,
  269776 bytes.
- **EMU-SHA256SUMS:** 8 entries, in the emu variants' order:
  - BUILD.txt and size.txt;
  - g7250-boot.elf (91f93834...);
  - the merged ELF;
  - the app-a and app-b measurement ELFs and BINs.
- **SHA256SUMS** is unchanged: the same 7 entries as in review 269, identical to the fw-m4
  copy.

## Checks
- **Shared folder:** EMU-SHA256SUMS gives 8 of 8 OK, and SHA256SUMS gives 7 of 7 OK.
- **Made by one rgate job at dedd9601** (rgate-meas-merge-dedd9601.raw and
  meas-merge-dedd9601.out):
  - ==COMMIT== dedd960121c6..., "rgate: ended DONE code 0", MERGE 0;
  - `--repro --measurement-image`, then g7250-imgtool merging the boot and the app-a image, as
    build.sh merges the emu variants;
  - the job's own boot.elf (91f93834...) and app-a-measurement.elf (3ae403df...) have the same
    sums as the folder's;
  - the merged ELF it wrote has the given sum ffc6a8c7....
  
  So the addition is reproduced from the cleared commit, not assembled from other files.
- **The image itself is unchanged.** The merged ELF only combines the cleared boot stage with
  the cleared measurement app-a, and the measurement image's markers (never a release, never
  an update) still hold.

## The four checks
- **Traceability:** no new code or text; the files are build outputs of the cleared commit.
- **Tags:** none claimed.
- **Indirect leaks:** none.
- **Safety under 0023 and 0025:** emulator-only use of a measurement image that is never a
  release. Nothing in a release set changes.

## Verdict
CLEARED, no findings. The cleared dedd9601 measurement folder now includes merged-measurement.elf
and EMU-SHA256SUMS.
