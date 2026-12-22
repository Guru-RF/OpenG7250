# HIS gate review 265: spec/draft b16e1e39..a2001de1 (0150 (a) applied)

Requested by openg7250 on 2026-12-22. One commit, a2001de1, pushed. ON8ST accepted 0150 option
(a), and this commit applies it.

## Range checks
- b16e1e39 (the cleared spec head, review 264) is an ancestor of a2001de1. The range has one
  commit and no merges. origin/spec/draft is a2001de1. Author and committer are on8st.
- Six files changed, 61 lines in and 20 out: network-interface.md, analysis/m4-evidence.md,
  decisions/0150, CHANGELOG.md, traceability-auto.md and the checklist.
- Saved for the record: .work/clean-room/r265/spec.diff and msgs.txt.

## The change
- **Annex P:** there are now four emulator test builds. A new paragraph covers the "Emulator
  threshold-mode keying build":
  - emu-keys plus a feature of fw's naming that replaces the simulated P-RF-3 with mode 0:
    P_rf_off 1000 mW and t_rf_off 30 ms as the simulated decay bound (encoding
    00 000003E8 00007530);
  - every other value and guard is emu-keys', and it is never built with emu-ddc0;
  - its runs count only once the gate has reviewed the image;
  - it is evidence for T-A1-36, -37, -41 and -49 only, never for a guard-time case, 0109
    item 2 or a radio test.
- **The rows:** T-A1-36, -37, -41 and -49 name the build.
- **m4-evidence section 7:** gives the values, their source and the checks: P_rf_off is
  above 0; P-SEN-3's 500 mW is not above it; t_rf_off + t_settle = 50 ms, under 98.75.

## Where the values come from (checked at the cleared tb head 9edce6c8)
- **The model's constants:** product/refmodel/src/rfpath.rs has `P_RF_OFF_MW: u32 = 1_000` and
  `T_RF_OFF_US: u64 = 30_000`. They came in with c2f1385f, which is in the cleared tb history.
- **The model's mode-0 option:** product/refmodel/src/main.rs has `--build-prf3 mode0:<mW>`.
- **tb's threshold-mode rows:** testbench/t_reset_rf.py runs the model in mode 0 with
  P_rf_off at 1 W and holds 5000 mW (HOLD_MW). The setting dates from a9d3a82d, also in the
  cleared history.
- **tb's simulated set:** encodings.py still holds P-RF-3 in mode 1 only
  (`b"\x01" + u32(0) + u32(30_000)`), as the text says.

These are the reference model's own design values. There is no stock or EEPROM basis (D2), and
the text says t_rf_off is "the simulated decay bound, ... not a measured one".

## The four checks
- **Traceability:** no hardware statement. The values are named as simulated, with their
  source.
- **Tags:** none claimed.
- **Indirect leaks:** none.
- **Safety under 0023 and 0025:** the build is test-only under Annex P's rules, counts only
  after a gate review, and never serves a guard-time case.

## Scans
- **Token scan of the added lines:** no hits.
- **Commit-message scan:** no hits.

## Open
- **264 N1 applies at the build's review:**
  - the start-log and BUILD.txt markers;
  - that the product image check refuses it;
  - the identity guard;
  - that it stays outside out/;
  - that its encoded P-RF-3 equals 00 000003E8 00007530.

## Verdict
CLEARED, no findings. The cleared spec head is now a2001de1.
