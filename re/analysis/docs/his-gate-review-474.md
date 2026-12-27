# HIS gate review 474: spec/draft 4579ce66..347b464f

Verdict: **CLEARED**, no findings, one note (N1).
Cleared spec/draft head: 347b464f.

## Range
- 4579ce66 is an ancestor of origin/spec/draft 347b464f. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+5 -1): spec/network-interface.md (T-B9-01) and spec/CHANGELOG.md.
- Saved in .work/clean-room/r474/.
- openg7250 reports ff, lint 0 of 609, trace 0 and scan clean.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.

## Content
T-B9-01 now says:
- the stream's start and end while keyed run keyed by PTT, inside B10.5's underrun bound;
- the stream ends 25 ms after its last packet (B2.3 item 2), while the underrun unkey comes no earlier than the underrun time after the DUC FIFO runs empty (at least `t_rf_off` + `t_settle` + `t_step` + 1.25 ms). So the radio is still keyed after the end, and the 1 ms rules are judged from 4 ms after it until the unkey;
- a CW key that the radio forms has no stream (B10.7), so it is a 1 ms case.

**Editorial, as stated.** The 4 ms is B9.4's own "2 × *T* (4 ms) after the estimated end". The 1 ms for radio-formed CW is B9.4's "keyed with CW that the radio forms ... it stays 1 ms". The row only says how the test meets B9.4, which answers tb's question behind the T-B9-01 placement (473 N1).

## Note
- **N1. "So the radio is still keyed after the end" depends on the underrun time in force.**
  - On this build it holds by a wide margin: the floor is about 52 ms after the FIFO runs empty, against the stream's end 25 ms after the last packet plus 4 ms.
  - With radio values where `t_rf_off` + `t_settle` is small, the floor shrinks. A host underrun time near the floor could then unkey before end + 4 ms, leaving no 1 ms window to judge.
  - Have the row (or tb) require an underrun time in force long enough that the unkey comes after end + 4 ms plus the gaps to be judged, and report the window's length. An empty window would then be a part, not a silent pass.
  - Next commit. Not blocking.

## Clean-room
Spec text. No stock behaviour.
