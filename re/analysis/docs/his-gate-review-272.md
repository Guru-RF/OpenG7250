# HIS gate review 272: fw/v2-m4 dedd9601..45e5017c (threshold-mode keying build)

Requested by openg7250 on 2026-12-23. One commit, 45e5017c, pushed. It builds 0150 (a)'s
emulator threshold-mode keying build, against review 264's N1.

## Range checks
- dedd9601 (the cleared fw/v2-m4 head, review 268) is an ancestor of 45e5017c. The range has
  one commit and no merges. origin/fw/v2-m4 is 45e5017c. Author and committer are on8st.
- Eight files changed, 192 lines in and 10 out: board/app Cargo.toml, main.rs and net.rs;
  board/check-no-test-text.py; build.sh; crates/radio Cargo.toml and calset.rs; forbidden.rs.
- rgate-test-45e5017c.log: 315 "test result: ok" (the radio crate's tests run again with
  prf3-mode0), FAILED 0, FULL-LINE-OK 2, ten RUN and ten CLIPPY-OK, "rgate: ended DONE code
  0", ==COMMIT== 45e5017c. Release slot A 229004.
- Saved for the record: .work/clean-room/r272/fw.diff and msgs.txt.

## Against review 264's N1

| Point | In 45e5017c | Met |
|---|---|---|
| Its own feature, never with emu-ddc0 | emu-keys-prf3-mode0 = emu-keys + g7250-radio/prf3-mode0; compile_error with emu-ddc0 | yes |
| Its P-RF-3 encoding exactly 00 000003E8 00007530 | calset.rs `P_RF_3 = [0, 0,0,0x03,0xE8, 0,0,0x75,0x30]` under prf3-mode0; a host test asserts the bytes, mode 0, 1000 mW and 30 000 us, as tb ab3a304b's P_RF_3_MODE0 | yes |
| Start-log marker | "TEST emu-keys build: threshold mode (0150): P-RF-3 mode 0, P_rf_off 1000 mW, t_rf_off 30 ms; emulator only, never for a radio", to the console and the log | yes |
| BUILD.txt markers | emu_keys_build: true, emu_keys_prf3_build: true and build_prf3: mode0:1000, each checked; the folder loop gains tmout mode0:1000 | yes |
| Refused by the product image check and first-install | check-no-test-text.py --expect on the image, with the new names in TEST_FEATURES; first-install refuses it for its header mark (build.sh fails otherwise) | yes |
| Outside out/ | out-emu-keys-prf3/ with its merged ELF and EMU-SHA256SUMS, never SHA256SUMS; the release is refused if it carries the marker | yes |
| The identity guard | every other value and guard is emu-keys', since the feature includes emu-keys | yes |

The build check the_threshold_mode_keying_build_is_its_own_build_and_never_reaches_a_release_0150
holds these points. Three existing pins take new counts, and each of their assertions is kept.

## The four checks
- **Traceability:** no hardware statement. The values are the reference model's simulated
  ones (reviews 265 and 266).
- **Tags:** none claimed.
- **Indirect leaks:** none. No stock or EEPROM value (D2).
- **Safety under 0023 and 0025:** nothing of the build reaches a release (slot A 229004 is the
  release, unchanged but for the header step). The image is test-only, emulator-only and
  refused by both product tools.

## Scans
- **Token scan of the added lines:** no hits beyond the existing feature names.
- **Commit-message scan:** none of concern.

## Note (not a finding)
- **N1:** the full line's ten clippy runs cover emu-keys, emu-ddc0 and emu-keys-ddc0 for
  g7250-app, but not emu-keys-prf3-mode0. build.sh does compile it in the check build, and the
  radio crate's tests run with prf3-mode0. An eleventh clippy run, `--release -p g7250-app
  --features emu-keys-prf3-mode0`, would hold it to the same lint bar as the other builds.

## Verdict
CLEARED, no findings. Review 264's N1 is met in code. The cleared fw/v2-m4 head is now
45e5017c. The image itself comes as an image-set review after the count.
