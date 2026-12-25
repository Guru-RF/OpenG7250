# HIS gate review 333: fw/v2-m4 09eb8f02..660a2a4e

Verdict: **CLEARED**, no findings. Two nits (N1, N2), neither blocks.
Cleared fw/v2-m4 head: 660a2a4e.

## Range
- 09eb8f02 is an ancestor of origin/fw/v2-m4 660a2a4e. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed: product/firmware/crates/safety/src/keypath.rs (+95), product/firmware/crates/safety/src/tx.rs (+2).
- Saved in .work/clean-room/r333/ (diff.txt, msgs.txt, keypath.rs at the head).

## Scans
- Diff token scan: one hit, "latched" in the new comment. That is the firmware's own first-element latch, not a stock item.
- Message scan: latch, MHz (the bench stimulus, 7.1 and 14.05 MHz), register (TxCore::arm_state_reg). All generic.
- stock, V1.0.1, V2.0.1, factory: 0 in the message.
- No assert was removed. The asserts added are all in the new host tests.

## Content
- **The fix.** If key_through_relays does not key at once, the device is iambic, and a CWX key sequence is still running (key_wait == Some(Cwx)), the held paddles are latched as first_press. This is the same rule on_high_priority already applies to a press that arrives during the sequence. It rests on B10.5a items 4 and 6 and A3.9a items 3 and 4 (spec 6775dca2), not on stock behaviour.
- **Safety under 0023 and 0025.** The latch only keeps the request alive. It does not bypass the key rule:
  - poll_key_wait still keys through try_key_from, which checks the key rule again at each pass. A refusal or inhibit gives the key up and clears first_press.
  - The latch is also cleared when the relays refuse, when a relay wait is cancelled, and in end() and unkey().
  - A release inside the settle still forms no element (A3.9a item 3), and a straight key latches nothing.
  - What gets sent is one whole element plus the hang delay. That is the spec's iambic behaviour, not extra keying.
- **Tests.** The two new host tests run on the board's timer model (CwShared): tb's break-in case, and a key landing at once or after one call. The message says that without the fix the first test sends 0 ms. The bench terms in the comments (byte 5 0x88, 20 wpm, the relays' t_settle, the DDC0 and DUC0 bands) are the stimulus and are fine on the product side.
- **tx.rs.** TxCore::arm_state_reg is marked #[inline(never)]. The register value is unchanged; this only saves flash.
- **Clean-room.** The emulator observations cited are timings of this firmware's own image on the bench, not stock behaviour. No pins, no register maps beyond cleared tables, no stock values.

## Full line (rgate-test-660a2a4e.log)
- 325 "test result: ok", all with 0 failed. FULL-LINE-OK 2.
- 11 ==RUN==, 11 CLIPPY-OK, no FAILED.
- "rgate: ended DONE code 0 (job) after 20m". ==COMMIT== 660a2a4e344966c5158d215d52f4bce8d64f1ec3.
- The safety crate run on line 57 has 428 passed, against 426 at 09eb8f02: +2, the two new tests.
- Flash: slot A 225068 and slot B 225100 of 262144 bytes, both ok.

## Nits
- **N1.** The new tests were inserted between the existing doc comment ("emu's T-B10-51 on f0d1c1f5 ... break-in, iambic, 20 wpm, a press released while the board's key sequence still runs ...") and its own test, with_the_board_s_keyer_timer_a_dot_released_inside_the_key_sequence_is_sent_whole_t_b10_51. That doc now attaches to a_dot_held_through_the_relays_settle_..., and the old test has no doc. Move the doc back above its test at the next touch.
- **N2.** The new code comment says "key-on 10.6 ms and no element". The commit message says the key came on 20.73 ms after the press. Say which reference point each figure uses, or make them agree.
