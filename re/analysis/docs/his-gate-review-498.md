# HIS gate review 498: tb/v1.1 89ca549a..03d2f381 (emu's 73a8d45a lane d findings)

Verdict: **CLEARED**, no findings, one note (N1).
Cleared tb/v1.1 head: 03d2f381.

## Range
- 89ca549a (cleared in 496) is an ancestor of origin/tb/v1.1 03d2f381. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Six files changed (+172 -55).
- Saved in .work/clean-room/r498/.
- **Units:** I ran the full discover on a detached checkout of 03d2f381, since removed: 2112 tests OK.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: seven, each replaced for the keyed-reset method, and none looser:
  - DDC0 in DUC0's band is now 6 of 6, the resets included;
  - the 101 keyed resets are counted apart from the 103 plays;
  - the reset key sequences are asserted (the dot at F_TX, then idle; PTT with DUC0 at F_OTHER, then released);
  - the last learned key is on DDC0's band.

## Content
The image moves relays only when keyed; rx_state_changed has no caller until P-RF-1 (the A3.1b gap, recorded in 497). The bench now resets bands by keying, as I said in my view of 27 Dec:
- **T-B10-51's band resets key:** one dot with DUC0 at F_TX and the hang delay before each repeat of (2) and before (4); a brief PTT key with DUC0 at F_OTHER, then DUC0 back, for the PTT case. So each case's press on the other band needs a relay move, and the planned repeats can reach 100 (467). A band change between overs is a real use, on the release code path.
- **Path.learn** (494's A3 rows) learns each word by a short PTT key with DUC0 in its band, the last on DDC0's band, armed only. Coinciding words stay parts. Still no relay map in tb.
- **The B11 rows** name TX_STATE bits 3, 4 and 5, and TX_ARM_STATE's state and drop reason, where PTT did not key. That is diagnostics for the lane d failures (the phases' session possibly passing the 1 s watchdog under load). The placement is the owner's pair, 1444 bytes, 0 before 1, 10 ms apart.
- **The phases' session ends with a numbered stop** newer than the last number. `CLEAR_CALIBRATION` 57 had been the bench's unnumbered stop, discarded in numbered mode (B11.6a). A bench fix.
- **duc.fifo's model form only on the model** (`model_fifo`). emu's duc.fifo is another fixture and no evidence (t_0142), so on the emulator the FIFO checks are parts (T-B10-10, -11, -17, -21, -24, -34, -35, -38).
  - `underflow_unkey` then falls back to the bench's own time of the last packet. That is earlier than the radio's FIFO running empty, so the "no later than 110 ms after the underflow starts" bound is only stricter there. No false pass.

## Note
- **N1. T-B10-17's FIFO part does not block a pass.** T-B10-17 ("DUC-specific byte 5 bit [0] (EER) set refuses TX IQ with reason 12") is not declared `whole`. Its `refused_case` part on the emulator ("the host's DUC I&Q not accepted: the reference model's duc.fifo") sets no `no_pass`.
  - So on the emulator the row can pass on the refusal reason and on no key, with "refuses TX IQ" not judged directly.
  - Not keying safety, since no key comes either way.
  - The other users of `refused_case` are in T-B10-10, which is `whole`.
  - Set `ctx.no_pass` with that part (as in 425 and 461), or declare T-B10-17 `whole`.
  - Next commit. Not blocking.

## Clean-room
Judging code. No stock behaviour.
