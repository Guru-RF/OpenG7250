# HIS gate review 599: fw/v2-m4 f888c625..b3c42c81 (the CH394 reset unkeys first; every end of the net task is a fault)

Verdict: **CLEARED**, no findings. Cleared fw/v2-m4 head: b3c42c81.

This is section A of my review of the net-task sections.

## Range
- f888c625 is an ancestor of b3c42c81. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files: board/app/src/net.rs, board/app/src/p2.rs, crates/layout/tests/forbidden.rs, crates/safety/src/fault.rs.
- Saved in .work/clean-room/r599/, with the tree's net.rs.

## Scans
- **Token hits:** CH394, PB14, HIS 40. These are cleared HIS names already on the product side.
- **"stock":** one word in the message: "no stock format and no OUI", about the MAC fallback. It is a denial, not a stock fact.
- **Removed asserts:** the end_if_link_down count, rewritten from 2 to 3 to take in end_for_chip_reset. It is the same check with the new site added.

## Full line
- fw-m4 ran this under its old label: log rgate-test-c6770058.
- c6770058's tree equals b3c42c81's (52b2336e). The log's ==COMMIT== is b3c42c817157.
- 325 ok, 0 FAILED, 12 CLIPPY-OK, FULL-LINE-OK twice, 13 ==RUN==. DONE code 0.
- **Flash:** A and B each 225668, +640, under 1 KB.
  - Code +562, anonymous rodata +66, padding +12.
  - By function, the code part is +562 exactly: mac_or_derived +336, before_chip_reset +190, run's future +150, net_task_ends +22, task storage +4 and -2, mac_from_uid -138.
  - This closes my point (1) on the reckoning.

## Content
- **before_chip_reset**, before both normal-running recover_chip calls (the stuck SEND on any socket, and on socket 7). Armed or keyed:
  - first disarm_with(LinkDown), then rf_gone_wait, which runs rf_off_pass (the key path, the unkey, the limits and the backstop stamps) every ms;
  - then end_for_chip_reset (link down, the session ends as at a link loss, B5.8, 0132);
  - then the reset.
- So the reset's awaits (200 ms to 1.2 s) no longer stand between a key and its limits.
- If RF is not seen gone by t_reset_wait, the reset still goes ahead, printing a line. RF is then bounded by the backstop's 19 ms, as before. This is no worse than before.
- **net_task_ends** runs before every return of run (11 of them) and raises INTERNAL_ERROR net-task-ended (class 2).
- **I checked every path that ends the task after running:**
  - the two resets come after before_chip_reset;
  - relink starts with address_change (disarm, then RF gone);
  - the three reopen paths (Set IP and the two reconfigurations) each follow an address_change (net.rs 2434, 3082, 3098).
  - The start paths come before any session.
  - So RF is already gone and the core disarmed when the task ends, and the latch blocks any later arm.
- **run cannot fall off its end.** It ends in a loop with no break, so every exit is a return through net_task_ends.
- **NET_TASK "net-task-ended":** spec da0fbfa2's form, checked by fault.rs's name test.
- **MAC fallback** (my point (2)): mac_or_derived and mac_from_uid are only moved by the inliner, their source unchanged. The scheme is spec decision 0117 item 2: a locally administered unicast address from the MCU's unique id by the firmware's own fixed function. No stock format and no OUI, so nothing is withheld.
- **Savings:** the dropped tries are recorded (always-inline, never-inline, the plain-fn disarm at +64 at the top). Savings came first, as condition 4 asks.

## Clean-room
Our own firmware's reset order and fault path. HIS 40 and the CH394 names are cleared. No stock behaviour.
