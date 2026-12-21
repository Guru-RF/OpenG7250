# HIS gate review 222: spec/draft 61a067ba..44b4ae5d and tb/v1.1 6012eb8b..820008c7

Requested by openg7250 on 2026-12-21. One spec commit (44b4ae5d) and four tb commits
(af53f2de, da5aa0f6, 204db583 and 820008c7), all pushed.

## Range checks
- 61a067ba is an ancestor of 44b4ae5d, and 6012eb8b of 820008c7. Neither range has a merge.
  origin/spec/draft is 44b4ae5d and origin/tb/v1.1 is 820008c7. Author and committer are
  on8st.
- **Spec import (da5aa0f6):** `git diff 44b4ae5d da5aa0f6 -- product/spec` and
  `git diff 44b4ae5d 820008c7 -- product/spec` are both empty. catalogue.json and .md are
  rebuilt.
- **tb:** t_cw.py and t_emu_b10.py, plus three unit files (test_b10_33_ends.py,
  test_b10_51_hang.py and test_cw_prime.py).
- Saved for the record: .work/clean-room/r222/spec.diff, tb.diff and msgs.txt.

## The change
- **44b4ae5d (spec, editorial):** A3.4d's hang delay runs from the end of the last element's
  mark (its key-off, B10.5a item 6). The transmission ends 0 to 10 ms after the hang delay
  in force, within 0020 §16's tolerance. T-A3-51 adds the case with packets continuing, at
  2000 to 2010 ms after the mark. The 2061 ms figure is an emulator observation of the
  project's own image. CHANGELOG entry.
- **af53f2de:** a paddle edge is now a change from both bits clear. A keepalive logged before
  the press is no longer edge 0. press_note records what key.log's hp held before the press.
- **204db583:**
  - With net.inject, the priming dot (held one unit) and the schedule go as one injected
    train, with the logs started before it.
  - after_prime judges only from the schedule's first placed packet.
  - A prime that formed no mark is a runner fault, never a pass.
- **820008c7:** T-B10-51 (t_b10_e03) reads TX_STATE and the T/R lines through an after_train
  hook, right after the train and before any log read. It checks that the break-in dot is a
  full mark from RF enabled, 60 ms +-1.2 ms (B10.5a items 4 and 6).

Every term is a bench or spec term: key.log, cw.log, rf.log, hw.observe's T/R lines (cleared
in HIS 85), TX_STATE and its unkey reason, DUC-specific bytes, High Priority byte 5 and
net.inject. The "chain A bit 7" text is unchanged context.

## The four checks
- **Traceability:** no new hardware statement in either branch.
- **Tags:** none claimed.
- **Indirect leaks:** none. No stock item, value or sequence enters. The 0 to 10 ms tolerance
  comes from the project's decision 0020.
- **Safety under 0023 and 0025:** text and test pacing only, with no key path or firmware
  change. The new checks are stricter: a full dot from RF enabled, TX_STATE read inside the
  hang delay, and a missing prime raises a runner fault. openg7250 reports clean exports
  1643, 1651 and 1658 OK, the reference model passing 8 of 8 CW rows unlocked, spec lint 0
  and 608 ids.

## Scans
- **Token scan:** the only hits are TX_STATE values written in hex in the new unit test
  (0x00000001, 0x00010000), which are the product's own register values.
- **Commit-message scan:** no hits.

## Verdict
CLEARED, no findings. The cleared spec head is now 44b4ae5d and the cleared tb head is
820008c7.
