# HIS gate review 489: spec/draft 5468cdfa..f16be97d

Verdict: **CLEARED**, no findings.
Cleared spec/draft head: f16be97d.

## Range
- 5468cdfa is an ancestor of origin/spec/draft f16be97d. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+7 -4): spec/network-interface.md (T-A3-17, T-B10-22, T-B8-16), spec/CHANGELOG.md and spec/traceability-auto.md.
- Saved in .work/clean-room/r489/.
- openg7250 reports ff, lint 0 of 609, trace 0 and scan clean.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.

## Content
T-A3-17, T-B10-22 and T-B8-16 each now say: "Its refusal is shown on a build that holds P-ATU-1; on a build without it, `NOT_CALIBRATED` comes first in A3.9b item 1's order and is the answer, with no start, and the row's own refusal is not shown there (HIS-08; 0032)."

- **Checked against A3.9b item 1** (spec, from line 2250): "Where several apply, the answer carries the first of: `BUSY`, `NOT_OWNER`, `BAD_VALUE`, `NOT_CALIBRATED`, `NOT_ARMED`, the no-op ..., `KEYED`, `NOT_KEYABLE` (0022 §73 item 6; 0032)."
  - `NOT_CALIBRATED` comes before each row's refusal (`KEYED`, `NOT_ARMED`, `NOT_KEYABLE`).
  - So on a build without P-ATU-1, which per fw-m4 is every image today, those refusals cannot be shown.
  - The rows now state what follows from the existing order. Editorial, as stated.
- **Safety:** without P-ATU-1 the start is refused (`NOT_CALIBRATED`), the latches stay unwritten, and the strobes stay inactive (A3.9b). The refusal is earlier, not missing.
- **What it leaves:** these three rows are shown only on a build with P-ATU-1, after HIS-08 (the radio day, 0122). Until then their results are `NOT_CALIBRATED`, and no pass is claimed for the row's own refusal.
- traceability-auto's count moves from 9 to 12 for the added citations.

## Clean-room
Spec text. No stock behaviour.
