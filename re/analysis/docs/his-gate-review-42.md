# HIS gate review 42 — clean-room check of fw/v2-m4 87b176a3..92aea5a7 and fw/v2-m3 c1985ceb..20fd60e6

Asked by openg7250 on 2026-12-10. The question: do these ranges carry any
hardware fact beyond his/next d3da8b9e and review 36?

All commits have the on8st noreply address as author and committer. The
diffs are in `.work/clean-room/r42/`, with the two merges' hand
resolutions, `git show --cc`, in `merges-cc.diff`.

**Scope.** The request calls the m3 side of the two merges (e6e2c26f,
0f9d3337) "already cleared". The gate had not seen these m3 commits since
review 39:
- cab6b519: build.sh's out-emu-keys/;
- e6e2c26f: the identity read only for a marked image, which is review 39
  N1;
- 0f9d3337: the emu-keys step log.

They were reviewed here, together with c1985ceb (K1, K2) and the asked
commits.

| Commit | What | Source | Result |
| --- | --- | --- | --- |
| e6e2c26f | `image::check_for` takes `on_emulator` as a function, called only for a test-marked image; a host test panics if an unmarked image asks | review 39 N1 | **N1 fixed**: a release boot never reads 0x58024BFC |
| c1985ceb K1 | emu-keys: at a missing identity, a key run under way is dropped without `safe::reassert`. The key path then unkeys at once, putting the pins back in order and the bias record to 0, as the Err branch does | ours; RF never came on in such a run | fine |
| c1985ceb K2 | the net task wakes at the key's settle end | B10.5 | ours |
| 0f9d3337 | emu-keys step log: a 16-entry FIFO into READ_LOG; A3.9a item 1c's names (PB14, bias 2, 7, 8) | HIS 85 as cleared; T-A3-80 | ours |
| cab6b519, 14b784be, 84407906, 92aea5a7, 20fd60e6 | out-emu-keys/ and out-emu-ddc0/, EMU-SHA256SUMS; the emu-ddc0 build's test-image mark, start line, discovery byte 23, first-install and boot refusal (as emu-keys, reviews 39 and 41) | ours | ours |
| merges a3ce5131, 45a39bed | resolutions: the step log and `rx::hold_begins` side by side in `key_step` and `unkey_step`; forbidden.rs's hold test updated to match | ours | fine |

- The emu-ddc0 start line says "byte 23 the rate index, P-RX-2's other
  bytes 0". That is 0134 H3 and H4, the model's, in a TEST line that never
  reaches a release.
- No commit adds a pin, register, address or part beyond the cleared HIS.
  None carries a factory sequence, value or timing.
- The identity check paths are unchanged:
  - key path and relay_state for emu-keys (reviews 34, 39);
  - bus permit for emu-ddc0 (review 41).

**fw/v2-m4 87b176a3..92aea5a7 and fw/v2-m3 c1985ceb..20fd60e6, with the m3
commits merged since review 39: CLEARED.** No hardware fact beyond his/next
d3da8b9e and review 36. Review 39 N1 is fixed.
