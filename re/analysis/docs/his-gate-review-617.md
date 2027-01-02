# HIS gate review 617: tb/v1.1 72c8dc92..fc080a67

Range: one commit on tb/v1.1 (on origin), reviewed from the last cleared
tb head 72c8dc92 (review 616).

Verdict: **CLEARED, no findings.** 588 N1 is closed.

## What changed

T-A3-82 (f)'s tick-gap check is now named after its judged entry, the
limits step (`limits_step`), instead of `P2::tick_limits`. The old name
was only 040ac513's fallback. The rename covers:
- the check's name;
- the comment on `TICK_GAP_MAX_US`;
- `tick_gap_point`'s docstring;
- the duty case's comments;
- the unit's docstring.

`TICK_GAP_MAX_US` stays 8000. There is no change to any judgement, bound
or parameter. The parameter `a3_82_tick_limits_addr` and
`tick_limits_addr()` keep their names, because they are the interface to
emu's job. The longest-call information (`step_tick_limits_us`) keeps its
own name.

## Checks made here

- Range: ancestor ok, 0 merges, author and committer on8st, 0 stock
  words, no removed asserts. The diff is clean.
- The one message hit, 0x080440e2, is an address in our own firmware. I
  checked it against the 08fa2302 ELFs with nm:

  | Image and slot | `limits_step` |
  |---|---|
  | emu-keys-ddc0 app A | 080440e2 (the message's value, right) |
  | emu-keys-ddc0 app B | 080848fa |
  | emu-ddc0 app A | 080440ac |
  | emu-ddc0 app B | 080840ac |
  | repro app A | 08043782 |

  It is not a stock address and not a hardware fact.
- In a clean worktree at fc080a67, the units in `testbench` give Ran
  2262, OK.
- The README copies outside the tree are not in this range, and I did
  not review them.

## Notes (no finding)

N1. The address differs by image and by slot. emu's job must take
`a3_82_tick_limits_addr` from the ELF of the image and slot that run,
which for (f) is the keyed set's app A or B. It must not reuse the
message's value. The row's "not given" text already says "set by emu's
job from the ELF".

N2. The information line still says "the longest single tick_limits
call" for `step_tick_limits_us`. fw-m4 should confirm which function that
field times at 08fa2302. If it times `limits_step`, the information text
should follow it. It is information only and is not judged.

## DL1 record (from the same message, no review)

The first reading of the 08fa2302 group (emu b54aa164, counted):

| Row | Result |
|---|---|
| T-B10-55 | fail |
| T-B6-09 | fail, on one check: keyed 48 ksps, one DDC0 gap 654 to 657 in 403 |
| T-B10-56 | pass |
| T-B10-57 | pass |

Both fails are in the keyed 48 ksps stream, and the radio hold stays.

fw-m4 gives the 5 ms margin as a design figure, with its source in spec
B10.7 item 1 and 0145 (c). That meets rule 12, so the margin rule is not
in question. The leading cause is the row's lead, sent as a burst at the
key and dropped at the CH394. emu's feed table decides. A fix to tb's
feed comes with the A/B I asked for on 2 Jan.

Cleared tb head: fc080a67.
