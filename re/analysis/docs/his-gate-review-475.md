# HIS gate review 475: tb/v1.1 f8354737..8d10c5ca

Verdict: **FINDINGS**, one (F1), in T-A1-26's retry. T-B9-01 and the reference model are right.
The cleared tb/v1.1 head stays f8354737.

## Range
- f8354737 (cleared in 467) is an ancestor of origin/tb/v1.1 8d10c5ca. Two commits (2e132996, 8d10c5ca), no merges.
- Author and committer are on8st <258096273+on8st@users.noreply.github.com> on both.
- Saved in .work/clean-room/r475/.
- **Units:** I ran the full discover on a detached checkout of 8d10c5ca, since removed: 2038 tests OK.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0. The scan shows only the catalogue hash.
- Removed asserts:
  - the reference model's `seen >= 150` (a status packet every 1 ms keyed), replaced by the (b1) period beside a DUC stream;
  - the other lines are spec prose in the import.

## Content
- **8d10c5ca.** tb's product/spec tree is 2d468c84, identical to spec/draft 347b464f's (cleared in 474).
- **T-B9-01 (2e132996).** The keyed window beside the DUC feed is judged by 0152 (b1): the first status within 3 ms, every gap at most 3 ms, and any 100 gaps 200 ms ± 1 % (`KEYED_DUC`). CWX without DUC keeps 1 ms. That is B9.4 and 473 N1's placement.
  - The stream end and start cases follow 347b464f, inside the underrun bound.
  - 474 N1 is taken up: the window's length is in the label, an empty window is a part with `no_pass`, a start outside the key is a part with `no_pass`, and windows under 100 ms judge every gap, with the mean noted as not applying.
- **The reference model** (product/refmodel radio.rs): 2 ms status while keyed by PTT, not CW, with an owner DUC packet within the stream's 25 ms. That is B9.4 with (b1). The model now matches the spec it is the reference for.

## Finding
- **F1. T-A1-26's retry can hide a real reply loss.** For each round, if a source is short, the round is run once more and the second judged. The first round is only noted ("a borrow of port 7251, A1.11?").
  - So an image that drops a management reply now and then would pass whenever the second round is clean.
  - The bench cause (a DHCP renewal's 2 s borrow of port 7251, A1.11, 0041) is real: emu showed it in net.log for the 0cec9687 count. But the retry does not check that cause; it assumes it. And `port_open` before a round does not stop a borrow starting during the 1 s round.
  - **Fix:** repeat a short round only when the radio's own record shows a borrow overlapping it. On the emulator, net.log's socket swap to DHCP 68 inside the round's window, with the short sources' missing replies inside it. Name it in the detail.
  - Otherwise judge the first round: a short round with no borrow in it fails.
  - Where no such record is offered (the model, or a radio without net.log), judge the first round, or make the retry's round a part with `no_pass`.
  - Keep the first round's figures in the detail either way.

## Clean-room
Judging code and the reference model. No stock behaviour.
