# HIS gate review 266: tb/v1.1 9edce6c8..ab3a304b (0150 (a) in tb)

Requested by openg7250 on 2026-12-22. One commit, ab3a304b, pushed.

## Range checks
- 9edce6c8 (the cleared tb head, review 262) is an ancestor of ab3a304b. The range has one
  commit and no merges. origin/tb/v1.1 is ab3a304b. Author and committer are on8st.
- Three files changed, 39 lines in and 1 out: testbench/encodings.py, testbench/t_reset_rf.py
  and unit/test_reset_rf.py. Nothing under product/spec changed. tb's spec copy is still
  29b8cae3; a2001de1 is cited in a comment but not imported yet.
- Saved for the record: .work/clean-room/r266/tb.diff and msgs.txt.

## The change
- **encodings.py:** P_RF_3_MODE0 = `b"\x00" + u32(1_000) + u32(30_000)`, that is
  00 000003E8 00007530: mode 0, P_rf_off 1000 mW, t_rf_off 30 ms. It sits beside P4's P-RF-3,
  mode 1, which is unchanged. A comment names 0150 (a), spec a2001de1 and the model's constants.
- **t_reset_rf.threshold_mode:** it takes the model's build value from P_RF_3_MODE0
  (mode0:1000) instead of a literal.
- **Units:** the bytes; mode 1 unchanged; the model's rfpath.rs constants read from the file and
  equal to the encoding; threshold_mode sets mode0:1000.

## The four checks
- **Traceability:** no hardware statement. The values are the reference model's simulated
  constants, as reviewed in 265. The units now hold them equal to the model's source, so the
  two cannot drift apart.
- **Tags:** none claimed.
- **Indirect leaks:** none.
- **Safety under 0023 and 0025:** test values only. The mode-1 value the emu-keys builds hold
  is unchanged. Clean export 1744 OK. On the model, T-A1-37, -41 and -49 pass, and T-A1-36 and
  T-A1-51 skip as before.

## Scans
- **Token scan of the added lines:** no hits.
- **Commit-message scan:** no hits.

## Note (not a finding)
- **N1:** tb cites spec a2001de1 but has not imported it, as in review 217's note 1. The next
  import must give an empty diff against a2001de1, or a later cleared spec head.

## Verdict
CLEARED, no findings. The cleared tb head is now ab3a304b.
