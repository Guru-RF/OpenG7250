# HIS gate review 426: fw/v2-m4 96ac206e..0cec9687

Verdict: **CLEARED**, both commits, no findings. j4's fix and j3 (A) are in.
Cleared fw/v2-m4 head: 0cec9687.

## Range
- 96ac206e (cleared in 410) is an ancestor of origin/fw/v2-m4 0cec9687. Two commits (5886a726, 0cec9687), no merges.
- Author and committer are on8st <258096273+on8st@users.noreply.github.com> on both.
- db0449a9 was never pushed; 0cec9687 replaces it.
- Seven files changed (+121 -4).
- Saved in .work/clean-room/r426/.

## Full lines
Each commit's own log shows 325 "test result: ok" with none failing, twelve ==RUN== and twelve CLIPPY-OK, FULL-LINE-OK at the chain's end, no FAILED, its own ==COMMIT==, and "rgate: ended DONE code 0".

| Commit | Flash A | Flash B |
|---|---|---|
| 5886a726 | 224716 | 224748 |
| 0cec9687 | 224876 | 224908 |

That is +160 over 96ac206e, still under ef9bbf45. openg7250 accepts it inside 371fe598's margin.

## Scans
- Diff token scan: no hits. Message scan: "bias", our own term.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: one, the safety_tick_due layout pin. It is replaced by the same pin naming safety_due_us.

## Commits
1. **5886a726, j4.**
   - SeqActuator gets now_us(). UnkeyRun::start now sets since_us from the time read after RF off's writes (the drive's 0, then the FPGA's RF off), and never earlier than the time it was called with: `a.now_us().map_or(now_us, |t| t.max(now_us))`.
   - So RF gone, and with it SEND, comes at least `t_rf_off` after RF off has taken effect. That is A3.9a item 1's order and B10.5's "unkeyed" (RF off taking effect), the fault emu measured at 20 µs on 07d02618.
   - On item 1c's failing path, bias_safe runs before since_us is set, so RF gone counts from the bias being safe too, as item 1c says.
   - The host test has RF off's writes taking 25 µs, and checks RF gone and SEND not 1 µs before `t_rf_off` after them.
   - BoardSequence's now_us is the board clock.
2. **0cec9687, j3 (A)**, the harmless addition agreed in 410.
   - P2::safety_due_us is one extra due time for the safety tick: the pending unkey's RF-gone time, or else the keyed timeout's own time (session::keyed_timeout_due_us: the first whole ms past `KEYED_TIMEOUT` from the last acted packet, as KeyPath::tick judges it).
   - Only one applies at a time, rightly: while an unkey waits for RF gone, the keyed timeout has nothing left to unkey.
   - It is kept out of line, which brings the cost to 160 bytes from db0449a9's 1120.
   - The idle wake stays on RF gone. Keyed, the status packet wakes the net task every 1 ms (2 ms beside a DUC stream), so the timeout is judged within that of its time.
   - The host test, with a check every 0.1 ms, gets RF off between KT and KT + 1.1 ms at every tick phase.
   - The held-datagram rule (f3857a77, KT + 3) is unchanged.
- **j3's cause** was the bench's delivery lag, not the image (417). So (A) only tightens a margin that was already met. It changes no rule.

## Clean-room
Our own firmware's timing. No hardware fact, no stock behaviour.
