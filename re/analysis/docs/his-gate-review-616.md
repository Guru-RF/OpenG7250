# HIS gate review 616: tb/v1.1 55f14c16..72c8dc92

Range: one commit on tb/v1.1 (on origin), reviewed from the last cleared
tb head 55f14c16 (review 608).

Verdict: **CLEARED, no findings.**

## What changed

- `testbench/catalogue/build.py`: `TIMEOUTS["T-A3-83"] = 300`, with a
  comment that names the row's parts.
- `testbench/catalogue/catalogue.json`: T-A3-83 gets `"timeout_s": 300`.
  No other row changes.

## Checks made here

- Range: ancestor ok, 0 merges, author and committer on8st, leak scan of
  the diff and the message clean, 0 stock words, no removed asserts.
- The budget against the row's own code (`t_a3_83.py` at 72c8dc92):
  - (a) and (b) each hold `HOLD_S` = 10 s, plus settle and pre-stop
    streaming under 1 s;
  - (c) has two RESTARTs, up to 40 s each on the emulator (ek32), plus
    holds under 1 s;
  - (d) has two holds of `HOLD_S` under the duty load.

  That is about 125 s of emulated time. 300 s covers it with margin, and
  the 30 s default would end the row in (c), as the commit says. The
  value is a test budget. It is not a firmware timing or a stock value.
- In a clean worktree at 72c8dc92, `catalogue/build.py` rebuilds
  `catalogue.json` with no difference. The units in `testbench`
  (`python3 -m unittest discover -s unit -t .`) give Ran 2262, OK.
- The row stays blocked until emu's time-base fixture, as its catalogue
  note says. The change only matters once that fixture exists.
- No hardware fact and no emulator detail reaches the product side.

Cleared tb head: 72c8dc92.
