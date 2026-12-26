# HIS gate review 348: spec/draft 124ab598..81711261

Verdict: **CLEARED**, no findings. 347 F1, N1 and N2 are closed.
Cleared spec/draft head: 81711261. It includes 124ab598, whose normative text review 347 found correct.

## Range
- 124ab598 is an ancestor of origin/spec/draft 81711261. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Five files changed (+30 -14):
  - decisions/0152;
  - spec/network-interface.md;
  - spec/CHANGELOG.md;
  - analysis/r1.0-pr-checklist.md;
  - analysis/release-notes-r1.0-draft.md.
- Saved in .work/clean-room/r348/.
- openg7250 reports ff ok, lint 0 of 609, trace 0, regmap clean and scan clean.

## Scans
- Diff token scan: only the context lines naming commit ids of earlier gate-cleared ranges.
- Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
- **347 F1. Closed.**
  - The decision is now stated as ON8ST's, dated 2026-12-26 and relayed by the openg7250 session, with a reference to gate review 347 F1. It appears in 0152 Applied, CHANGELOG Decisions, checklist section 3 and the release notes, which all now say the same thing.
  - It matches ON8ST's word as openg7250 relayed it to me:
    - (b1) applied;
    - the step-bound item under (a), measured by no `gap_1029` rise while keyed on the emulator rerun;
    - (b2) back to ON8ST only if both together still leave `gap_1029` rising.
  - The item is described as "the same results at lower cost", the meaning of (a), and 0152 (a) keeps the safety tick's work as it is. That fits fw-m4's plan to serve port 1029 between a long step's parts without changing the order of management answers.
  - The figures named (the `GET_STATS` answer of 4 to 6 ms, a console print) are about our own firmware on the emulator. They are not stock behaviour.
  - "Then fw builds the period switch and the step fix" puts both before tb's reruns.
- **347 N1. Closed.**
  - At a stream start, *T* changes from the first packet after it.
  - At the stream's end, B9.4 now says the radio places the end at 25 ms after the last packet's arrival, a time only the radio knows. The test estimates it from the last packet's arrival on the wire and judges the 1 ms rules only from 4 ms after that estimate.
  - In between, the 3 ms gap bound across either change still holds, so the transition stays bounded.
  - T-B9-01 follows.
  - Nit, not raised: "2 × *T* (4 ms)" uses the outgoing *T* of 2 ms. The figure in brackets settles it.
- **347 N2. Closed.** The new B9.4 Host note says three things:
  - keyed beside its own DUC stream, a host sees gaps of up to 3 ms;
  - the 2 ms period is in no record field;
  - a host that judges status timing from the record allows 3 ms there.
- **Safety.** No limit, tick or stop rule changes. The rates and tolerance are as cleared in 347.
- **Clean-room.** A decision record and test-judging text only. No stock behaviour, no new hardware fact.
