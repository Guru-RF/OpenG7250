# HIS gate review 264: spec/draft 29b8cae3..b16e1e39 (0150 proposed)

Requested by openg7250 on 2026-12-22. One commit, b16e1e39, pushed. It adds decision 0150, a
simulated P-RF-3 in mode 0 for an emulator build, as proposed, not accepted.

## Range checks
- 29b8cae3 (the cleared spec head, review 262) is an ancestor of b16e1e39. The range has one
  commit and no merges. origin/spec/draft is b16e1e39. Author and committer are on8st.
- Four files changed, 118 lines in: decisions/0150 (new, 110 lines), CHANGELOG.md,
  traceability-auto.md and the checklist. No spec text, register map or test row changes.
- Saved for the record: .work/clean-room/r264/spec.diff, msgs.txt and 0150.md.

## What 0150 proposes
- **The gap:** no build holds P-RF-3 in mode 0 (RF gone only below P_rf_off). So T-A1-36, -37,
  -41 and -49 run only on the reference model.
- **Options:**
  - (a) a fourth emulator test build: emu-keys with tb's mode-0 simulated values;
  - (b) mode 0 in place of mode 1 in emu-keys, so that T-A3-76, -80 and -81 lose their
    guard-mode cases;
  - (c) no change.
- **Recommendation:** spec recommends (a).

## As openg7250 asked me to check
- **The simulated values stay test-only.** Under (a), the build is added to Annex P "Emulator
  test builds" under the same rules as the existing ones:
  - never a product, and the product image check refuses it;
  - the guard;
  - its own folder and sums file;
  - its start log names it.
  
  The mode-0 values (P_rf_off, t_rf_off) are tb's simulated values from the reference model's
  table, "the build's only, as Annex P requires of every simulated value". Release and
  measurement builds hold no P-RF-3 until a set is stored.
- **No hardware claim.** "Which mode the radio uses is pending hardware (HIS-07, HIS-12)" is
  correct. 0150 claims no P_rf_off, t_rf_off or decay figure for the radio. Mode 0 against the
  firmware is otherwise shown only by host tests and on the radio once P-RF-3 is measured.

## The four checks
- **Traceability:** HIS-07 and HIS-12 are cited as pending, which is right. No new hardware
  statement.
- **Tags:** none claimed.
- **Indirect leaks:** none. No stock value or EEPROM calibration enters (D2).
- **Safety under 0023 and 0025:** a proposal only. Option (a) keeps mode 1's emulator evidence
  for T-A3-76, -80 and -81, and adds evidence for the A1.9 refusal paths (59, RF_NOT_KEYED)
  before the radio.

## Scans
- **Token scan of the added lines:** HIS-07, HIS-12 and bias. All are cleared names.
- **Commit-message scan:** no hits.

## Note (for the application, not a finding)
- **N1:** if ON8ST takes (a), the gate review of the new build kind will check, as for
  emu-keys:
  - the start-log marker and the BUILD.txt marker;
  - that the product image check refuses the image;
  - that the guard acts only with the emulator's identity present;
  - that the image is outside out/;
  - that its P_rf_off and t_rf_off are tb's reference-model values, named in m4-evidence
    section 7, with no basis in stock behaviour or in a unit's EEPROM calibration (D2).

## Verdict
CLEARED, no findings, as a proposal. The cleared spec head is now b16e1e39.
