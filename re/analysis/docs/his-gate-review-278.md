# HIS gate review 278: fw/v2-m4 45e5017c..bcec14b3 (the measurement folder's emulator files from build.sh)

Requested by openg7250 on 2026-12-23. One commit, bcec14b3, pushed.

## Range checks
- 45e5017c (the cleared fw/v2-m4 head, review 272) is an ancestor of bcec14b3. The range has
  one commit and no merges. origin/fw/v2-m4 is bcec14b3. Author and committer are on8st.
- Two files changed, 20 lines in: build.sh and crates/layout/tests/forbidden.rs.
- rgate-test-bcec14b3.log: 315 "test result: ok", FAILED 0, FULL-LINE-OK 2, eleven RUN and
  eleven CLIPPY-OK, "rgate: ended DONE code 0", ==COMMIT== bcec14b3. Release slot A 228972,
  unchanged.
- The eleventh run is `cargo clippy --locked --release -p g7250-app --features
  emu-keys-prf3-mode0 -- -D warnings`, so review 272's N1 is met.
- Saved for the record: .work/clean-room/r278/fw.diff and msgs.txt.

## The change
- **build.sh's measurement section,** in this order:
  1. SHA256SUMS over the same seven files as before, made first and unchanged;
  2. merged-measurement.elf, the image tool's merge of the folder's own g7250-boot.elf and
     app-a ELF ($ma);
  3. EMU-SHA256SUMS over every file, in the emu folders' order.
- That order is the one I checked by hand in review 271: BUILD.txt, size.txt, boot, merged,
  app-a ELF and BIN, app-b ELF and BIN.
- **The build check
  the_measurement_folder_has_the_emulators_merged_elf_and_its_sums_beside_sha256sums**
  holds:
  - the order SHA256SUMS, then the merge, then EMU-SHA256SUMS;
  - the merge's inputs, the folder's boot and $ma as its app-a ELF;
  - merged-measurement.elf in exactly two code lines (made once, listed once), so it is never
    in SHA256SUMS.
- **WIP build:** SHA256SUMS 7 of 7, EMU-SHA256SUMS 8 of 8.

## The four checks
- **Traceability:** no hardware statement.
- **Tags:** none claimed.
- **Indirect leaks:** none.
- **Safety under 0023 and 0025:**
  - The measurement image's release sums stay as they were.
  - The emulator file is added beside them and never into them.
  - Nothing in a release changes.

## Scans
- **Token scan of the added lines:** no hits.
- **Commit-message scan:** no hits.

## Verdict
CLEARED, no findings. Review 272's N1 is closed. The cleared fw/v2-m4 head is now bcec14b3.
