# HIS gate review 601: fw/v2-m4 0f4e95ef..cd201a69 (management requests get safety-tick points while armed or keyed)

Verdict: **CLEARED**, no findings, two notes. Cleared fw/v2-m4 head: cd201a69.

This is section B of my review of the net-task sections.

## Range
- 0f4e95ef is an ancestor of cd201a69. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files: board/app/src/net.rs, crates/layout/tests/forbidden.rs, crates/radio/src/mgmt.rs, crates/radio/tests/common/mod.rs, crates/radio/tests/mgmt.rs.
- Saved in .work/clean-room/r601/.

## Scans
- Token and message scans: no hits. stock and similar words: 0.
- **Removed asserts:** the check_ticked count, rewritten from 4 to 5 to add the request's closure.

## Full line
- Log rgate-test-eb03ed7f (old label). Its tree equals cd201a69's (1ae1ab02). ==COMMIT== cd201a6950af.
- 325 ok, 0 FAILED, 12 CLIPPY-OK, FULL-LINE-OK twice, 13 ==RUN==. DONE code 0.
- **Flash:** A and B each 225812, -48 (code -72, rodata +20, padding +4).
  - By function: run's future -158, the closure +46, its FnMut shim +46, execute -8, task storage +2. That sums to -72.

## Content
- **Ctx::tick** is an `Option<&mut dyn FnMut()>`. Server::tick_point calls it:
  - right before and right after execute;
  - in execute, after a write's HMAC check and before the write's own work.
  - It is None in the host tests, so their handling is unchanged.
- **The board's closure** runs check_ticked (1027, the key path, the limits, then 1027 again) when the core is not disarmed or the key path is keyed or keying. Pinned.
- **Host test:** at least two ticks, and the same reply bytes with or without a tick.

## N1: ctx.armed and ctx.p2_session are taken before the request's ticks
- check_ticked inside the request can change the arm state.
  - It can only lower it: a limit trip, the keyed timeout or a session end disarms.
  - Arming comes only from TX_ARM on port 7250 (P2::register_packet), which check_ticked never reads. I checked P2::cnc's HighPriority arm: it keys only through the key path.
- So a stale `armed = true` only ever refuses a write that could have gone through. Safe.
- Pin that check_ticked and its callees never reach register_packet or write_tx_arm, so the stale flag stays in the safe direction. Or re-read armed after each tick point.
- For the next commit on these files; not blocking.

## N2: the longest single command between two tick points
- The commit already names this as open: execute's longest single command, keyed and armed, between two tick points.
- A command over the 8 ms section bound needs its own tick points inside. Measure it on emu before a keying build.
- Not blocking.

## Clean-room
Our own firmware's request handling. No stock behaviour; no hardware value.
