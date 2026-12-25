# HIS gate review 290: tb/v1.1 d4883c61..c872817a

Requested by openg7250 on 2026-12-25. Four commits, pushed, product side (the test bench and the
reference model):
- 06b184ca: T-A1-10's timeout;
- 661ed683: decision 0151 in tb;
- 91bf0728: the import of spec 4c42f38d;
- c872817a: the bench fixes from the dedd9601 count.

## Range checks
- d4883c61 (the cleared tb head, review 282) is an ancestor of c872817a. The range has four
  commits and no merges. origin/tb/v1.1 is c872817a. Author and committer are on8st on all four.
- Saved for the record: .work/clean-room/r290/diff.txt, msgs.txt, and lic.txt (661ed683
  alone).

## 06b184ca, T-A1-10
- The timeout is 400 s. The bench bounds named in the comment and the message sum to 345 s:
  40 + 40 + 50 + 80 + 120 + 15.
- The unit checks that it stays at or below T-A1-73's 600 s.
- Only the timeout and the catalogue stamp change. No check changes.

## 661ed683, the licence
- 245 files. Every changed line is a licence line:
  - "GPL-3.0-or-later, (c) 2026 ON8ST." becomes "MIT, Copyright (c) 2026 Joeri Van Dooren
    (Guru-RF) and ON8ST." in the inline notices;
  - `license = "MIT"` in Cargo.toml;
  - the two README lines.
- The four other changed lines are the wrapped halves of the same notices.
- At c872817a, `git grep GPL` finds nothing in `testbench/` or `product/refmodel/`. Every
  copyright line names the joint holders.
- That is the notice of 0151 and LICENSES.md as review 288 cleared them (spec 86d2685a).
- The range has no vendored or third-party file. The refmodel changes only in its licence
  lines; no other commit touches it.

## 91bf0728, the import
- `git diff 4c42f38d 91bf0728 -- product/spec` is empty, so the import is exact. 4c42f38d lies
  inside spec ranges already cleared (reviews 284 extended and 285).
- The override keeps T-B11-18 an emulator row, after "a rate without loss" matched the radio
  keyword. A unit covers it.
- Note: the catalogue's `spec.commit` stamp reads c0c723ac, the import before this one. The
  stamp comes from the tree at build time, before this commit existed. The inputs' sha256 is
  current. That is cosmetic and pre-existing, and I raise no item.

## c872817a, the bench fixes
- **T-B5-23:** the load thread's management reads wait in host time and call no fixture. These
  are load answers, not judged ones.
- **T-A2-07:** "B is owner at once" is now judged on the radio's clock from net.log. Where
  there is no net.log and the host clock is not the radio's, it is a part. The model keeps the
  host's receive times. This is the spec's 150 ms in the right time base.
- **T-B11-17 and T-B11-18:** they run at the loss-free rates, per spec 4c42f38d (review 285).
  T-B11-17 now makes no rate change to or from 192 ksps. The row judges such a change only when
  one is made, so that is within the row.
- **T-B10-44 and the primed CW rows:** inside a transmission, the key-on is the element's mark
  start (cw.log, else key.log). Outside one, the check stays on the A3.9a key sequence's start.
  The 5 ms bound is unchanged.
- **T-B10-51 (3):** a new plan check, that the press is released before press + `t_settle`.
  This is stricter.
- **T-B10-13:** the keys ask for drive 255, so that "no SEND" is not explained by a zero drive.
  This is stricter.
- **T-B6-09:** GET_STATS around every sub-run, reported as information. No judged check is
  removed.
- **T-A1-30 and T-A1-35:** judged in the boot that was current when the event started
  (`boot_count` at start, `this_boot(events, boots)`, the first boot of sock.log). See F1.
- I found no removed assert. The checks changed only by time base or by plan, or they were added.

## Clean room
- No HIS fact is added.
- The bench names it uses (the PA DAC bias channels, High Priority byte 345, the CH394Q) are
  already in the spec and the earlier tb text.
- No stock behaviour is described.
- **Token scan:** the hits are all in the imported spec copy, identical to cleared spec text.
- **Commit-message scan:** no hits.
- **Stock words:** only in the imported 0024 and 0151 text (Xiegu's release).

## Findings
- **F1: with the judge moved to the event's boot, T-A1-35 has no check left that fails when the
  image resets itself after the event.**
  - Before c872817a, a reset after the event made the timing judge look at the wrong boot and
    fail. That is how the count showed the keyed-stall false trip, which fw 68872e55 (review
    287) has now fixed.
  - Judging in the event's boot is right for the ordering. But T-A1-35's other checks (the
    unkey, the drop with SESSION_CHANGED, the session's end, the address only after RF gone)
    all pass after a reset too, since a reset also ends the session and moves no address
    early.
  - So a regression of that fix (a reset about 20 ms into the wait for RF gone, then FAULT 19
    at the next start) would now pass T-A1-35 on the emulator. T-A1-30's C-3 case still
    catches it through its "answered 0" check, but its address case may not.
  - A1.11a and A1.6 C-1 ask for the unkey, the drop and the address change. A reset is none of
    those; it is an unexpected stop (A3.6).
  - The fix is a check in AddrTiming.judge and StoreTiming.judge: no boot event in hw.trace
    after the one current at start, while the image's run is still the same (or the log's
    keyed-stall entry absent, as T-A3-82 (d) does). `boot_count` already gives the number.
    The check would fail T-A1-30 and T-A1-35 on any unexpected reset inside the event.

## Verdict
FINDINGS F1. There is no clean-room leak. The licence part is clean and the import is exact.
The cleared tb head stays d4883c61 until F1 is answered. A commit that adds the check, with a
unit, is enough. The rest of this range needs no new review beyond that commit.
