# HIS gate review 308: spec/draft fc456cd4..897ce5ff

Requested by openg7250 on 2026-12-25. One pushed commit on the product side (the spec). It is
analysis text in m3-evidence.md, m4-evidence.md and the r1.0 checklist.

## Range checks
- fc456cd4, the cleared spec head, is an ancestor of 897ce5ff. origin/spec/draft is 897ce5ff.
- There is one commit and no merges. Author and committer are on8st.
- 3 files changed, 31 lines in and 12 out.
- Saved for the record: .work/clean-room/r308/diff.txt and msgs.txt.

## Clean-room scan
- The diff and messages have no hits. There are no hits for "stock", "V1.0.1", "V2.0.1" or
  "factory".
- The owner lines are in bench terms: "the bench's first datagram came before the radio had
  opened its ports", and "the sample-ready (DRDY) hang". They carry no emulator internals.

## Content
- **306 N2.** Both evidence pages now name the source:
  - emu's per-row report of 2026-12-25;
  - the kept copy, `.work/dedd9601-count-matrix.md` at the repository root (local, not
    tracked);
  - the 14 run ids, fw-dedd960-d488-soft to fw-dedd960-dd-d488-b7. They cover the repro, ek, dd
    and kd builds and the timed and DUC parts.

  The rows can now be traced back. **306 N2 is closed.**
- **The owners.** T-A1-14 and T-B3-06 are put on the emulator's start race. emu owns the fix, a
  ready check, and the image is not blamed. T-B6-09 is put on the DRDY hang, under emu's probe
  with fw-m4, and reruns on 6185106c. This is what openg7250 relayed after 306, and **306 N1 is
  recorded**.
- **The checklist's ctl line (304 N1 as openg7250 corrected it).** The holder is settled: the
  joint notice in ctl too, as in 0151 ("Beiden overal"). Only the session that makes the change
  is still open with ON8ST. Correct.
- **Section 7.** It says "six ctl files": five with a 64-hex string, and the sixth,
  tests/report_day.rs, with home paths only.
  - That matches the gate's notes and openg7250's leak-check.sh run.
  - psen2.rs is in the ctl list with the reason the gate gave.
  - The entries are proposed against origin/main's allow list, and the list holds all six.

## Verdict
CLEARED, no findings. 306 N2 is closed. 306 N1 and the 304 N1 correction are recorded. The
cleared spec head becomes 897ce5ff.
