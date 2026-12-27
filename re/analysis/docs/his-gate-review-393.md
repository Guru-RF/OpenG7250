# HIS gate review 393: tb/v1.1 156c5172..d31db204

Verdict: **CLEARED**, both commits, no findings. One note (N1).
Cleared tb/v1.1 head: d31db204.

## Range
- 156c5172 is an ancestor of origin/tb/v1.1 d31db204. Two commits (21d22d5a, d31db204), no merges.
- Author and committer are on8st <258096273+on8st@users.noreply.github.com> on both.
- Sixteen files changed (+560 -23). That includes product/refmodel (a model-only rf.log note, key_refused, with its test) and unit/test_item4.py (new, 14 tests).
- Saved in .work/clean-room/r393/.
- Units: I ran the full discover on a detached checkout of d31db204, since removed: 1957 tests OK, as tb reports.
- openg7250 reports the model at a3511c94: all 16 rows unchanged. T-A3-76 at d31db204: U 1001 of 1001, S 1000 (one named drop).

## Scans
- Diff token scan: PF6, PC7, PH11, PA10, PA11, PH12, SPI1 and PB14, all cleared HIS names, plus "latch" and "DAC" as tb's own terms.
- stock, V1.0.1, V2.0.1, factory: 0.
- "Removed asserts":
  - most hits are code lines with a variable named `asserts`;
  - one is a source-string check rewritten for the new hold (hold − QUIET_S);
  - one is a fixture moved from 30 to 40 ms, with a comment (a refusal before the bound);
  - four new unit cases are added.

## Content
- **21d22d5a, A3.9a item 4 at every unkey** (my check (e) of 27 Dec; trace.unkey_order_item4), by hw.trace's seq.
  - Between RF off (the drive's DAC channel written 0) and SEND's release, there may be no chain A write: no PA10 high, and no SPI1 byte latched by PA11.
  - After the release, PA10 must go high before the first chain A byte, and before the next key.
  - It is judged only where the SEND lines' ports are store-exact (rf.log running). Elsewhere it is "not judged: sampled" information, as I asked.
  - It applies to T-A3-73, -75, -76 and -79, T-B10-13 and T-B10-50 to -58. T-A3-81 is judged per case and now runs rf.log.
  - Chain A's bytes are told from chain B's by the next latch edge (PA11 against PH12). That is right for one shared SPI1.
  - **It would have caught unkey 399:** a chain A byte between drive 0 and the release is reported as "before SEND's release, not after it". So does every early release in emu's h4 rows.
  - **T-A3-62 (383 N1),** trace.stop_pin_order: from the fault handler's entry, the three lines are written, then PA10 high in a later write, within 20 µs, by seq. PB14 first is judged only on a store-exact event; otherwise it is a part, since port B is sampled after the boot.
- **d31db204, T-A3-76's key classes.**
  - The model's key_refused counts as a drop where the T/R line never left RX. This is model only, refmodel-tested.
  - A T/R return within 5 ms after a SEND release is the unkey's own step, so a late key is tested before a drop. That stops emu's key 7 counting as dropped; it now shows as "never".
  - A release under 1 ms before its edge is the bench's pair (key 9).
  - The bench now puts the edge 5 ms after the release, with no keepalive in the 6 ms before, and holds 70 ms. That answers 373 N1, the B11.6a 10 ms rule.
  - Coverage is checked over retunes whose key reached SEND, at 0.9, with the missed keys named.
- **My h5** (chain A bit 7 and PA10 unchanged between RF off and RF gone) comes in tb's next commit. unkey_order_item4 already covers the window up to SEND's release, which in a correct sequence follows RF gone.
- **Clean-room.** Judging code and a model-only log note. Cleared HIS names, no stock behaviour.

## Note
- **N1. stop_pin_order needs every T/R line written inside the window.**
  - It looks for a gpio event for each of PF6, PC7 and PH11 inside the 20 µs, and fails if one is missing.
  - If emu's store hook logs every write (the BSRR write), that is right.
  - If it logs only level changes, a fault taken while unkeyed, with the lines already at RX, gives no event, and the check fails falsely.
  - Ask emu which it logs. If only changes, accept "written, or already at the RX level with no write after PA10 high" for a line.
