# HIS gate review 531: fw/v2-m4 987f7d80..62b1964f (the folded fix for items 2, 4 and 8)

Verdict: **CLEARED**, no findings, one note (N1). Cleared fw/v2-m4 head: 62b1964f.
- Its set is the next keying candidate, once its image set is checked.
- N1 says why item 2 cannot yet be met by argument on it.

## Range
- 987f7d80 (cleared in 523) is an ancestor of origin/fw/v2-m4 62b1964f. Five commits, no merges.
- Author and committer of all five are on8st <258096273+on8st@users.noreply.github.com>.
- Ten files changed (+557 -65), all under product/firmware.
- Saved in .work/clean-room/r531/.

## Full line (rgate my7prrpe, fw-m4's log)
- `==COMMIT== 62b1964f9716043f275d33ee77ecc0078843c7c0`.
- 325 "test result: ok", none failing, 12 ==RUN==, 12 CLIPPY-OK, no FAILED.
- FULL-LINE-OK twice, the same as 987f7d80's and 25000c39's logs (the chain's end, and after the repro copy-back).
- "rgate: ended DONE code 0".
- Release flash A and B 224492, from 224812: -320.

## Scans
- Diff token scan: no hits.
- Message scan: latch, bias, HIS-07, EXTI, TIM6, Ch394, kHz, MHz. These are the firmware's own peripherals and cleared HIS names.
- stock, V1.0.1, V2.0.1, factory: 0.
- **Removed asserts:**
  - crc32's four table-entry checks, now over the RAM table, the same constants;
  - net.rs's sleep pins (the key-due wake, `safety_wake_us`'s form, the timer count), replaced by stricter ones over three sleep sites through `sleep_bound`;
  - DL1's admit order and `t0`'s place, replaced by the whole-vector pins.

  None loosened.

## Commits
- **f73cc2ed, keyseq (item 4).** KeyRun's `end_us` is taken from the clock after the last relay command (the T/R lines, then chain A's latch), never before. So the give-up's T/R return, and the key's Settle, SEND and RF all come `t_settle` after the last relay command.
  - The host test runs at every tick phase, with `recommand_before_settled` false (P-RF-2), and fails on 987f7d80.
  - Both sides are covered, as I asked on 28 Dec. The same definition as tb's 528 references.
- **52fcfaa7, DL1 counts the whole EXTI15_10 vector (item 8).** It counts every entry, shed ones included, from ExtiEnter's TIM6 time to ExtiLeave's.
  - The host test runs at 1333 cycles a period.
  - The priority pin in forbidden.rs: TIM6_DAC alone at P0, EXTI15_10 at P1 or lower, none but TIM6_DAC at P0.
- **dd09fee1, DL1's leaky bucket.** Time carries over slices, less the budget for each, and a second block is served only within the budget.
  - Note's floor: thread mode keeps at least 35 % of every 8 ms and 25 % of every 4 ms with a 900 µs entry.
  - The host test asserts the per-slice floor (1 ms less the budget, two blocks past it, every other edge shed) and that it is at least a tenth of the slice.
  - The storm-at-floor run under item 8 is still what decides whether (b) is needed.
- **a384a3ce, T-A3-76's tail (item 2).** emu placed the longest unkeys inside a DHCP renewal's borrow of socket 7, whose sleep took no RF-gone wake. The main sleep, the DHCP-borrow sleep and the receive-error pause now end by `sleep_bound_us`: the safety wake, and a key's settle end no sooner than 1 ms from now.
  - The host test covers sleeps of 1 ms to 1 s starting on either side of the RF-gone time, each ending by it with the tick due.
- **62b1964f, crc32's table built in RAM at first use.** Atomics, with an Acquire/Release flag; two first uses at once write the same values.
  - Its callers (layout header and select, store, update image, mgmt payload) are all thread mode, none in a masked section or a handler.
  - The build is once, about 256 bitwise bytes (on the order of 0.25 ms at 64 MHz), small against the IWDG's 2.177 s for the verify that does not feed it. A RAM table that went wrong could only fail a check, not pass a bad one by design.
  - By 439's rule I checked it function by function: `table()` is new; `update` takes it and loads with Relaxed; the remaining -320 B is the table's 1 KiB, less this code and a384a3ce's and 52fcfaa7's additions.

## Note
**N1, item 2 on this set.** fw-m4 leaves one sleep without the RF-gone wake: a management reply's wait for its events, bounded at 1 ms. This is stated in net.rs and session.rs, and the 416 B fix is held back.
- If an RF-gone time falls inside that wait, the tick runs up to 1 ms late, so T-A3-76's latest can exceed `t_step` (1 ms) on the release code path.
- Late is the safe direction for hot switching (RF is already off when the relays return), but it is against B10.5's `t_step`.
- So item 2 can only be met by argument if the wait takes `sleep_bound` too. The release margins of 576 and 608 B below the ceiling fit 416 B.
- Otherwise item 2 is met on this set only by emu's run plus a stated exception for the reply wait, which would need spec.
- My preference: put the 416 B fix in before the set is built.

## Clean-room
Our own firmware. No stock behaviour.
