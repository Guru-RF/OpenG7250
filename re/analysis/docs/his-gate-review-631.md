# HIS gate review 631: spec eb6f98bd on spec/draft 92975321 (local)

Range: one commit on the product clone's local spec/draft, reviewed
read-only from a local fetch, from the last cleared spec head 92975321.

Verdict: **CLEARED, no findings. Editorial.** spec may push it to
spec/draft.

## What changed

- A sentence above Table A3-2, after "(0107 item 3, amended by 0156)":
  - the count is per input, each trip counted by what its action does;
  - a second unreadable input is a trip of its own, as a later sample is
    (0107 item 4);
  - while the radio is already unkeyed by the first, the second input's
    UNKEY ends no transmission and adds 0;
  - it adds 1 only through a fault entry of its own (A3.5).
- A CHANGELOG Editorial entry.

What a fault entry is inside the fault state is left to 0160.

## Why editorial

- It is 0107 item 3 applied to 0156's unit: `UNKEY` counts only when it
  ends a transmission, and `FAULT` at every fault entry it causes.
- The citation of item 4 is right: "A later sample that crosses another
  threshold of the same limit is a trip of its own."
- 0156 made one input one trip, so a second input is a second trip by
  the same rule.
- It adds no MUST, moves no count that the accepted text did not already
  fix, and hands the open part (an entry while in fault) to 0160, the
  decision I advised in my answer on the fault-entry point.

## Checks made here

- Range: ancestor ok, 0 merges, author and committer on8st. The leak
  scan of the diff and the message is clean, with 0 stock words. No
  hardware fact.
- 0107 items 3 and 4 read at 92975321 agree with the sentence.
- It stays consistent with 0160's options. Under (a) or (c) a second
  reader's own SENSOR_IMPLAUSIBLE entry adds 1. Under (b) it adds 0.
  The sentence's "only through a fault entry of its own" holds under
  each.

Cleared spec head after the push: eb6f98bd.
