# HIS gate review 367: tb/v1.1 ffa50327..1ece02a7

Verdict: **CLEARED**, no findings. One note (N1).
Cleared tb/v1.1 head: 1ece02a7.

## Range
- ffa50327 is an ancestor of origin/tb/v1.1 1ece02a7. Two commits, no merges.
- Author and committer are on8st <258096273+on8st@users.noreply.github.com> on both.
- **b98bea17, the spec import.** tb's product/spec tree equals spec/draft 19d16964 (cleared in 365), tree for tree. The catalogue is rebuilt (catalogue.json and catalogue.md).
- **1ece02a7.** testbench/t_rx_loss.py (+105) and unit/test_b11_18_edge.py (new, 8 tests).
- Saved in .work/clean-room/r367/.
- Units: I ran the full discover on a detached checkout of 1ece02a7, since removed: 1915 tests OK, as tb reports.

## Scans
- Diff token scan: outside the imported spec text, only the catalogue's row titles and one line of code.
- Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- "Removed asserts": the one hit is a removed line of imported spec text (the E-GO line in the radio-day list), already cleared on spec. No code assert is removed.

## Content
- **The edge rule** (T-B6-09's, as the imported T-B11-18 row now gives it).
  - counted_window_b brackets each `GET_STATS` from its request to the drain after its answer, plus one packet.
  - edge_judged takes skips inside the window exactly. For skips with a packet in a bracket, any subset counts: rx_lost's rise minus the inside skips must be a sum of some of the edge skips.
  - That is "counts in either window", and no wider: the inside skips stay exact.
- **What each case counts.**
  - The forced losses use every skip.
  - The retune and rate change use only the bit-0-marked skips, as the row says ("rx_lost rises by exactly the packets skipped with byte 30 bit [0] set").
  - rx_late stays exact everywhere.
- **stop_restart** runs before the forced losses, at the loss-free rate. It clears and sets byte 7 bit [0], and checks two things:
  - neither counter rises (flagged skips only, with the edge rule);
  - no status packet in the 0.4 s after the restart carries byte 30 bit [0].

  That matches the row's new clause and B11.7 (spec 19d16964).
- **Model.** T-B11-18 skips in U, L and S as before (no rx.overrun or rx.late there). stop_restart runs and fails nothing. T-B6-09 passes unchanged.
- **Clean-room.** Judging code, and an import of cleared spec text. No stock behaviour, no hardware fact.

## Note
- **N1. stop_restart does not check for a skip at the restart.**
  - B11.7 and B2.7 say that across a stop the counter goes on by one per packet, with no skip, and that the discarded samples come "without a skip".
  - stop_restart judges rx_lost against flagged skips only. So a firmware that skipped the sequence at the restart without setting bit [0] would raise no counter and pass.
  - The row as written does not ask for this, so it is not a finding. But one more check would catch it: no skip at all between the last packet before the stop and the first after the restart.
