# HIS gate review 270: spec/draft a2001de1..06317e0b (docs)

Requested by openg7250 on 2026-12-23. Two commits, a07afab5 and 06317e0b, pushed.

## Range checks
- a2001de1 (the cleared spec head, review 265) is an ancestor of 06317e0b. The range has two
  commits and no merges. origin/spec/draft is 06317e0b. Author and committer are on8st.
- Three files changed, 41 lines in and 16 out, all under analysis/: the release notes,
  m4-evidence.md and the checklist. No spec text, register map or test row changed.
- Saved for the record: .work/clean-room/r270/spec.diff and msgs.txt.

## The change
- **a07afab5:** the release notes are brought to fw/v2-m1 dedd9601:
  - every interrupt the vendored HAL enables is masked or at its layout priority (6d5b7890 and
    dedd9601; reviews 261 and 268), held by build checks;
  - the earlier refusal of every arm;
  - 0150 (a), the threshold-mode build, test-only and not built yet;
  - the eec20e76 levers, the flash-work hold and the rx_lost pin;
  - decisions 0122 to 0150.
- **06317e0b:** the flash figure is corrected to slot A 228972 of 262144 (87.3 %), 1714 bytes
  below 88 %, from the dedd9601 set's size.txt (review 269). I checked: 262144 × 0.88 is
  230686, and 230686 − 228972 = 1714. m4-evidence section 7 cites tb ab3a304b's P_RF_3_MODE0
  (review 266) and c0c723ac's import (review 267).

## The four checks
- **Traceability:** no hardware statement. The notes repeat cleared facts.
- **Tags:** none claimed.
- **Indirect leaks:** none.
- **Safety under 0023 and 0025:** docs only.

## Scans
- **Token scan of the added lines:** MHz, EXTI and DMA. All are cleared names.
- **Commit-message scan:** no hits.

## Note (not a finding)
- **N1 (editorial):** the release notes say that "Before 6d5b7890" the read-back raised
  INTERNAL_ERROR and every arm was refused, "seen ... on 78191b7b to eec20e76". 6d5b7890 itself
  still refused every arm, because of the DMA vectors (openg7250's note after review 265, fixed
  in dedd9601). A later pass should say "before dedd9601 (78191b7b to 6d5b7890)".

## Verdict
CLEARED, no findings. The cleared spec head is now 06317e0b.
