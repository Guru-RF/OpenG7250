# HIS gate review 520: fw/v2-m4 0b86cc4f..f43176d2 (T-A3-76's lag, fix (a))

Verdict: **CLEARED**, no findings.
Cleared fw/v2-m4 head: f43176d2.

## Range
- 0b86cc4f (cleared in 508) is an ancestor of origin/fw/v2-m4 f43176d2. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Four files changed (+119 -47): board/app/src/net.rs, p2.rs, crates/radio/src/session.rs and crates/layout/tests/forbidden.rs.
- Saved in .work/clean-room/r520/.

## Full line
Its own log shows 325 ok with none failing, 12 ==RUN== and 12 CLIPPY-OK, FULL-LINE-OK, no FAILED, `==COMMIT== f43176d2`, and DONE code 0.

Flash A and B are both 224940: a saving of 96 and 128 bytes, from `P2::event` taken out of line.

## Scans
- Diff token scan: no hits. Message scan: "SPI1" and "register".
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: three layout pins, replaced by stricter ones.

## Product code (fix (a), my preference of 28 Dec)
1. **A past, unjudged RF-gone time wakes the net task at once.** `P2::safety_wake_us` replaces `unkey_gone_due_us().filter(|&t| t > now_us)`, which had filtered a past time out and slept to the next status packet or 2 ms tick. That was emu's 1.25 to 2.3 ms group.
2. **The safety tick runs inside `read_1027`,** the check every part ends in: after each 1029 datagram, each DDC0 slot and each part.
   - It is the same sequence as before (`tick_key`, a 1027 read, `tick_limits`, a 1027 read), gated by `safety_tick_due`, in `read_1027_once`'s place.
   - Before, two datagrams of about 1 ms each and a DDC0 slot could run without a tick.
- **RF gone and the relay command stay in the net task,** with one owner for chain A's SPI. Nothing moves into an interrupt, so 0154's "no SPI transfer runs masked" and A3.9a item 4's order are untouched.
- **What remains** is one part's length, one datagram's read and handling. emu's run on this set decides whether that is under `t_step`.
- `P2::event` folds six `register_destination` guards into one helper. The behaviour is unchanged.

## Tests failing on 0b86cc4f's code
- forbidden.rs `the_safety_tick_runs_at_every_check_of_1027_and_a_past_unjudged_rf_gone_time_wakes_the_net_task_at_once_t_a3_76`;
- session `going_to_sleep_with_the_rf_gone_time_past_and_unjudged_the_net_task_wakes_at_once_t_a3_76`.

Three existing pins are replaced by stricter ones.

## For keying
f43176d2's set is the next candidate: 510's list, with item 2 (T-A3-76's lag check, J > 0, the latest at most `t_step`, against key.log's rf or the DAC 0 + 50 µs, 517) the one 0b86cc4f missed.

## Clean-room
Our own firmware. No stock behaviour.
