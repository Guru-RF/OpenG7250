# HIS gate review 149: fw/v2-m4 3d4f86b7..5b5af363 (0142 implementation)

Requested by openg7250 (15 Dec). Cleared m4 head before: 3d4f86b7 (review 144).

## Gap and merge

`git log 3d4f86b7..5b5af363 ^ad70470b ^<other cleared heads>` leaves the merge 0265a846 and six fw commits: 4f8a45b2, 83452144, 03ee29da, 1f140830, 502c8b55, 5b5af363. All the spec commits that come in through the merge are ancestors of spec ad70470b, cleared in review 147.
Merge 0265a846 (3d4f86b7 + origin/spec/draft ad70470b): `git show --remerge-diff` is empty. `git diff ad70470b 5b5af363 -- product/spec` is empty, so m4's spec is the cleared spec.

## The six commits

| Commit | What | Gate view |
|---|---|---|
| 4f8a45b2 | record 1.2, 208 registers, 0xCF ddc0_keyed_max (ddc::DDC0_KEYED_MAX_KSPS 0); regmap 0x0000..=0x00CF; unasked parts | spec record offsets and values only (cleared in review 144) |
| 83452144 | 1029 read to its sequence number only while not armed and not keyed (P2::duc_header_only), whole from the arm | spec B10.7 item 3 as narrowed in review 144; the receive header is HIS 40, VERIFIED |
| 03ee29da | stream reason 15 and the keyed pause beside a DUC stream (not CW or tune) | spec terms; the pause stops DDC0 only, with no TX-path effect |
| 1f140830 | with P-RF-4 set, High Priority byte 1443 read alone at its offset (Ch394::udp_recv_tail, session::HP_TAIL); HP_BYTES_USED 346 | the same socket receive-buffer read fw already had, at an offset; no new register. This closes the fw re-review N1 tripwire |
| 502c8b55 | net order: DDC0 first unkeyed (or keyed CW or tune), 1029 first keyed beside a DUC stream | scheduling only |
| 5b5af363 | the combined emulator-only build emu-keys-ddc0 | see Safety |

Token scan over the six diffs: the hits are spec commit ids (ad70470b), record offsets and values, "CH394" in comments, and "register access" in budget text. All are cleared or pre-existing. No new pin, register, address or clock. "8-byte and 3-byte headers" is HIS 40 (VERIFIED) and the frame header fw already had.

## Safety (0023, 0025): 5b5af363

- The safety crate's compile_error for emu-keys with emulator-fpga-bus is removed. In its place, the app's main.rs refuses emu-keys with emu-ddc0 unless the app feature emu-keys-ddc0 is set. Only the app builds images, so the combination still needs that one explicit feature.
- On a radio both guards stay closed. `fpga_gate::permit()` reads the identity word at every call through `emu_keys::may_key`, and the key path reads it as 0129 does. The word reads 0 on the Main (HIS 10), so the bus permit is None and keying refuses. `EMULATOR` bus parameters exist only with the feature, and they are the emulator model's values, never the radio's.
- The image is marked a test image. build.sh checks that the first-install tool refuses it for that mark and that the product text check refuses both slots. Nothing of it goes into out/ or SHA256SUMS. It has its own folder out-emu-keys-ddc0/, its own EMU-SHA256SUMS, and a BUILD.txt that build.sh requires to hold emu_keys_build true, emu_ddc0_build true and build_prf3 mode1, plus ddc0_keyed_max 48.
- DDC0_KEYED_MAX_KSPS is 48 only under the radio crate's emu-keys-ddc0, which only the app's emu-keys-ddc0 sets. Every other build has 0, and there is no run-time override. This matches spec ad70470b.
- facts_in_force: the "keys with the HIS's incomplete facts, run_key refuses" test now runs only for emulator-fpga-bus without emu-keys. The combined build keys as the keying build, behind its identity check, which is the rule Annex P (review 145) allows.

No safe state is relaxed on hardware.

## Full lines

g7250-fw-m4 .work/logs/rgate-test-<id>.log, each run at its own commit:

| Commit | test result: ok | FAILED | FULL-LINE-OK | DONE code 0 |
|---|---|---|---|---|
| 4f8a45b2 | 237 | 0 | yes | yes |
| 83452144 | 237 | 0 | yes | yes |
| 03ee29da | 237 | 0 | yes | yes |
| 1f140830 | 237 | 0 | yes | yes |
| 502c8b55 | 237 | 0 | yes | yes |
| 5b5af363 | 285 | 0 | yes | yes |

Observation (not a finding): rgate-test-0265a846.log, the merge alone, has 3 FAILED and no FULL-LINE-OK. The failing test is register_table.rs `every_register_of_the_spec_table_answers_with_its_class_b8`, because the merged spec's record range 0x00CF came before fw's record 1.2. 4f8a45b2 fixes it, and every commit after it passes. The request's "all FULL-LINE-OK" holds for the six fw commits, not for the merge.

## Verdict

CLEARED, no findings. Cleared fw/v2-m4 head: 5b5af363. The images (including the first emu-keys-ddc0 image) are still to be reviewed.
