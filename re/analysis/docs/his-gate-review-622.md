# HIS gate review 622: tb/v1.1 e2843dee..c46c1382

Range: one commit on tb/v1.1 (on origin), reviewed from the last cleared
tb head e2843dee (review 618). Review 621 is kept for tb's local drafts
(02a7ced8, 024d9218, 3ffddc0b) with their A/B.

Verdict: **CLEARED, no findings.**

## What changed

- **T-A3-27** (`t_m3_rfpath.py`). On the emulator, `switch_record` stores
  `t_a3_27_switch` as information in the result's data, with a note. It
  holds:
  - the learned words by tx_band entry;
  - the relay_word before the switch and at the switch, with their t_us;
  - the edge mark and key 1's t_us;
  - P-RF-2 read back by GET_CALIBRATION on 7251 (`store_settle`: a
    big-endian u32 t_settle and the re-command byte; an error is named,
    never raised).

  No check is added, so no verdict moves. The key definition stays as it
  was; its fix is in review 621.
- **T-A3-82** (`t_a3_82.py`). `wait_restarted` replaces the fixed 0.3 s
  sleep after each backstop reset and each RESTART:
  - it waits for discovery to stop answering, within 5 s, and names it in
    a note if it never stops;
  - then `p2.wait_reachable` runs up to 40 s, as before.

  T-A3-83 and T-A3-85 import the same `restart`: six call sites in
  `t_a3_83.py` and `t_a3_85.py` at c46c1382.
- **Units:** `test_a3_27_switch.py` (new) and `test_a3_82.py`, +35.

## Checks made here

- Range: ancestor ok, 0 merges, author and committer on8st, leak scan of
  the diff and the message clean, 0 stock words, no removed asserts.
- No judgement, bound or parameter changed. The new record is
  information only, named as such in the code.
- The byte order of `store_settle` matches emu's reading of l08c's
  SET_CALIBRATION: the bytes 00 00 4e 20 01 give 20000 us and 1.
- This fixes what emu found for T-A3-82's 13th arm check. The old 0.3 s
  sleep let the old image, still answering before its reset about 1.1 s
  after the RESTART, pass the reachability wait. So the arm check then
  ran during the restart.
- In a clean worktree at c46c1382, the units in `testbench` give Ran
  2271, OK.
- No hardware fact or emulator detail is added on the product side,
  beyond the information record's relay words. Those are bytes the image
  writes, and the bench already reads them in rf.log.

## Note (no finding)

N1. The wait's second half is still discovery alone. After a reset the
image runs DHCP, then link-local probes at about +6.2 s, and announces at
about +13.5 s. If it answers a discovery broadcast before it holds its
address, `wait_reachable` can pass while unicast requests to 7251 are
still dropped as "not our address".

Check on the next T-A3-82 run that the first discovery answer after each
new start comes at or after the announce. If it does not, end the wait
with one unicast management read that answers, such as a register GET.

Cleared tb head: c46c1382.
