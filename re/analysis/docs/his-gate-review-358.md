# HIS gate review 358: fw/v2-m4 ef9bbf45..f3857a77

Verdict: **CLEARED**, all five commits, no findings. Two notes (N1, N2).
Cleared fw/v2-m4 head: f3857a77.

## Range
- ef9bbf45 (cleared in 356) is an ancestor of origin/fw/v2-m4 f3857a77. Five commits, no merges.
- Author and committer are on8st <258096273+on8st@users.noreply.github.com> on all five.
- Eleven files changed (+454 -44).
- Saved in .work/clean-room/r358/.

## Full lines
Each commit has its own log (g7250-fw-m4 .work/logs/rgate-test-<id>.log). All five show the same:
- 325 "test result: ok", none with failures;
- FULL-LINE-OK 2;
- eleven ==RUN== and eleven CLIPPY-OK;
- no FAILED;
- ==COMMIT== the commit's id;
- "rgate: ended DONE code 0".

| Commit | Flash A | Flash B |
|---|---|---|
| 4822f093 | 225260 | 225308 |
| 1d566f99 | 225356 | 225356 |
| cd9a22ac | 225356 | 225388 |
| 3c7efd6e | 225388 | 225388 |
| f3857a77 | 225548 | 225580 |

The rise over ef9bbf45 (225068 and 225100) is +480 on both. openg7250 waived the flash rule for these five, with a saving commit of at least that size to follow at the head after tonight's emulator rerun. I record that here; the saving commit is to be checked when it comes.

## Scans
- Diff token scan: only pin names that are cleared HIS names already used throughout the firmware (PA10, PF6, PC7, PH11, PB14, the chain A and B pins and latches), and our own comments.
- Message scan: the same pin names, and "register" meaning a CH394 register read.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: four, each replaced.
  - The three load-line pins in layout/tests/forbidden.rs that matched the old `println!` now pin load_line: printed at one place, the parts with the check between, written whole.
  - keypath's "the mark lives one pass" becomes "lives to the next fault check", plus a new test that the mark outlives three ticks.

## Commits
1. **4822f093, 0152 (a) step bound** (ON8ST, 2026-12-26; review 348). It is within the decision: "the same results at lower cost", with no change to the tick.
   - While keyed beside a DUC stream, read_hp runs after a management request's handling and after the limits' update from the configuration. The checks at receipt and before the reply stay, and the answers keep their order.
   - The console load line is formatted in parts of 12 fields into one buffer of LOAD_LINE_MAX (1830) bytes and written whole. read_hp runs between the parts only while keyed beside a DUC stream.
   - write_part makes the same bytes: Display now calls write_part(0, LOAD_FIELDS), and a host test checks that the parts equal the whole and that the longest line fits. The buffer is on the stack only inside an #[inline(never)] function.
   - read_bounds models 192 kS/s with two datagrams held. A 3.7 ms stretch loses a datagram at most phases, and parts of 925 µs lose none. See N1.
2. **1d566f99, 0152 (b1)** as spec 81711261 (reviews 347 and 348).
   - STATUS_BESIDE_DUC_MS = 2.
   - status_pass sets the clock's flag from keyed_beside_duc() and duc_stream_running(). The second is the B2.3 stream: the owner, feeding the DUC, 25 ms after the last packet, or held in the socket counting as an arrival.
   - At the start, the next packet comes on the old 1 ms schedule and the 2 ms period counts from it (B9.4 (3)). At the end, the 1 ms period applies at once from the last packet.
   - Immediate sends stay at most one per 1 ms. Unkeyed, the flag changes nothing.
   - The host test checks B9.4's tolerance with *T* = 2 ms (100 gaps 198 to 202 ms, every gap 1 to 3 ms), a gap of at most 3 ms across each change, and at most 2 ms after the end.
3. **cd9a22ac, T-A3-75 and -76.** ALL_BACK now writes PB14 first, then the T/R step (PF4, PF6, PC7, PH11, the chain B enable and latch, PH10), then PA10, chain A's output enable, last. Each pin is its own write.
   - This puts the relay move, as the bench reads it from chain A's latched bit 7 and its enable, strictly after SEND's release on PF6, PC7 and PH11 (SEND until P-SYS-8). That is A3.9a's order: RF off, SEND released, then the T/R relay.
   - RF is already off before this step. PB14 still drops the drive and bias to VrefL first.
   - Host tests pin PA10 after each T/R line and PB14 first. The 303 layout check pins the list's end.
4. **3c7efd6e, T-A3-79 at the key.** key_failed is no longer cleared at each tick's start. It lasts until the board's next fault check, where P2::sync_faults calls faults_synced on both paths (no change, and after a fault entry), or until the drop takes it.
   - So a tick between the failed key and the fault check no longer loses unkey reason 5.
   - It cannot report reason 5 for a later drop: it lives at most to the next fault check, which is tested ("a check with no drop ends it"), and a released key gets none.
5. **f3857a77, the keyed timeout from the arrival** (spec c2232be0 and 89400955; reviews 349 to 351).
   - **Stamp.** read_1027 stamps each datagram with `t`, taken per datagram right after hp_may_read finds it held and before the read. So the stamp is never before that datagram's arrival. With ms flooring and the tick's `age > kt`, an unkey is never earlier than KEYED_TIMEOUT after the arrival.
   - **Held datagram.** keyed_timeout_in_force asks port 1027's received size only when keyed and the age is in (kt, kt + 3]. If a datagram is held, the timeout in force becomes kt + 3. The read then updates last_hp only if the datagram is the owner's High Priority packet. Past kt + 3 the timeout acts whatever is held, so another sender cannot hold it off.
   - The window boundaries match the tick's own `>` comparison, and the host test covers them: not due, unkeyed, 501 to 503, 504, and empty.
   - The underrun bound and the stall backstop (`KEYED_TIMEOUT` + 20 ms, A3.6) are unchanged. 3 ms is well inside 20.
   - See N2 for the upper bound.

## Clean-room
- Our own firmware's timing, ordering and reporting.
- The pin names are cleared HIS names already in the product.
- No stock behaviour. D1, D2, 0023 and 0025 are not touched.

## Notes
- **N1. The host test's parts are shorter than the measured handling step.** read_bounds models the request as four parts of 925 µs. But fw-m4's row on 660a2a4e had step_mghandle_us at 1724 µs, and the new check comes only after the handling.
  - A 1.7 ms stretch is still inside the two-datagram hold (2.5 ms at 1.25 ms a datagram, less a read). So the design should hold, but the test does not show that case.
  - The emulator rerun's `gap_1029`, with no rise while keyed, is ON8ST's test of this item. Please read the step maxima beside it.
- **N2. The upper bound now rests on the 5 ms tick-gap figure.**
  - The const assert pins 3 + 5 + 1 + 1 ≤ 10: the held wait, the tick's longest gap, the stamp's lag and the ms rounding. The gap figure is an assumption, not something the build can check.
  - Before this commit the timeout had about 8 ms for the tick gap. Now it has 5.
  - T-A3-81 (a)'s worst trial against `KEYED_TIMEOUT` + 10 ms on the rerun is the check. tb's 354 now names that trial.
  - On the radio, whose steps are slower than the emulator's (SAFETY_TICK_DUE_US's own comment), T-A3-81 must show it again.
