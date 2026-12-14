# HIS gate review 110: fw/v2-m1 50216ddf..5a33f2a7 (merge of fw/v2-m4 c14d58d3), images 5a33f2a7

Date: 2026-12-14. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

On origin, fw/v2-m1 = 5a33f2a7. It is a merge with parents 50216ddf (m3, cleared in review 108)
and c14d58d3 (m4, cleared before). The cleared m1 head 1aa884f7 is an ancestor.

`git log 5a33f2a7 ^1aa884f7 ^50216ddf ^c14d58d3 ^17aa837f` lists only the merge itself, so there
is no gap. I read the merge with `git show --remerge-diff`.

- One conflict, at the end of crates/layout/tests/forbidden.rs. m3's test
  every_address_change_waits_for_rf_gone_before_the_new_address_a1_11a_t_a1_35 ends there, and m4's
  test ddc0_counts_packets_lost_after_a_send_through_accepted_lost_only follows it.
  - The resolution keeps both whole.
  - It closes m3's function with its own brace before m4's doc comment.
  - It leaves no conflict marker.
  - No other file differs from an automatic merge.
- p2.rs: both Ddc0::failed_sends calls (lines 594 and 1181) are in m4's form,
  `failed_sends(chip.accepted_lost(S1035), chip.sends[S1035 as usize])`. m3's older
  `failed_sends(chip.failed_deferred[...])` form is gone. This matches m4's pin in forbidden.rs.
- Full line: g7250-fw .work/logs/rgate-test-5a33f2a7.log has 230 "test result: ok" lines and no
  FAILED. It ends with "rgate: ended DONE code 0".

## Images 5a33f2a7 (for the count)

All three images were built in one job (build.sh --repro --emu-keys-image --emu-ddc0-image). The
build log is g7250-fw .work/logs/build-5a33f2a7-repro.log, and the job's raw log is
rgate-image-5a33f2a7-repro.raw. The job logs have 17 "no test text" lines, one "out/ holds
exactly what SHA256SUMS lists", and end with "rgate: ended DONE code 0". Each folder has a
BUILD.txt beside it that names commit 5a33f2a7108c.

| Image | BUILD.txt | Sums | Hashes in the build log |
|---|---|---|---|
| 5a33f2a7-repro | revision 5a33f2a710, build_prf3 none, repro yes | 24 of 24 pass | 24 of 24 |
| 5a33f2a7-emu-keys | emu_keys_build true, build_prf3 mode1, revision 5a33f2a710, repro yes | 8 of 8 pass | 8 of 8 |
| 5a33f2a7-emu-ddc0 | emu_ddc0_build true, build_prf3 none, revision 5a33f2a710, repro yes | 8 of 8 pass | 8 of 8 |

- The emu-ddc0 header points to the cleared HIS 80 (gate review 36; 0134).
- The repro BUILD.txt's first-install addresses are the product's own flash layout (0028).

Result: all three images are OK and cleared for the count.

## Checks

- The merge adds no text beyond its two cleared parents, apart from the closing brace.
- No pin, chip register, stock sequence, timing or value, EEPROM calibration or crystal value is
  added.

## Verdict

CLEARED, no findings. Images 5a33f2a7-repro, 5a33f2a7-emu-keys and 5a33f2a7-emu-ddc0 are cleared
for the count. The cleared m1 head is now 5a33f2a7. Review 94 N1 stays open for the next 0139
touch.
