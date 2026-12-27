# HIS gate review 455: tb/v1.1 fa59b776..3cf988f7 (with 451)

openg7250 numbered this "454".

Verdict: **CLEARED**, no findings. 451 F1 and F2 are closed. The range 15f38fde..3cf988f7 (451 and 455) clears whole.
Cleared tb/v1.1 head: 3cf988f7.

## Range
- fa59b776 is an ancestor of origin/tb/v1.1 3cf988f7. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Four files changed (+130 -59).
- Saved in .work/clean-room/r455/.
- **Units:** I ran the full discover on a detached checkout of 3cf988f7, since removed: 2016 tests OK.

## Scans
- Diff token scan: "DAC", our own term. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: two, replaced. The "bench delivery" part assert and the "nothing keys" name now read "nothing starts", with stricter cases added.

## 451 F1, closed (T-B11-13)
- **Judged in µs** on key.log's hp arrivals, against B11.6a's own figures: an edge at or below 9 ms from the last packet with the bit at 1 is ignored, at or above 11 ms accepted, free in between.
- **The precondition:** 28 and 50 at 9 ms or less, 42 at 11 ms or more. Fewer than 5 edges or 4 releases, or a failed precondition, gives a part with `no_pass` (lines 1378 to 1391).
- **The 20 ms edge:** a key start after its arrival and before the 25 ms release's arrival. No 4 ms figure, no rounding.
- **Nothing starts** from the 25 ms release to the 60 ms edge's arrival.
- **The 60 ms edge:** checked as keying only at a measured distance of 11 ms or more, as not keying at 9 ms or less, and as information (with the distance in µs) in the free band.
- That is what the row asks of the radio (the 8 ms and 12 ms cases), and no more.

## 451 F2, closed (T-A3-51)
- RF off is `trace.rf_off_ref`: the FPGA's RF-off write where traced, else rf.log's rf 0 (the drive DAC's 0, a lower bound), the first after the last High Priority packet, and named. No longer key 0 less the guard.
- SEND (hw.trace, store-exact) ≥ RF off + `t_rf_off`, with no tolerance.
- No RF off traced gives a part with `no_pass`. On emu-keys, where the drive in force can already be 0, that half is honestly a part unless the FPGA write is traced.
- T/R back in a later write by seq, as before.

## T-A3-13, as noted in 451
RF off comes from rf.log's rf 0 first, then key.log's rf. Only where neither has it is the key off less `t_rf_off` used. The age runs to the last datagram taken up to that RF off. Right.

## Clean-room
Judging code. No stock behaviour.
