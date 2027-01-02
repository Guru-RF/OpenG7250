# HIS gate review 632: spec, held branch spec/fault-entry, eb6f98bd..34a90af1

Range: one commit on the local branch spec/fault-entry, held, on the
last cleared spec head eb6f98bd. Reviewed read-only from a local fetch.

Verdict: **CLEARED as a held draft, no findings.** 0160 may go to ON8ST.

## What changed

- `decisions/0160-what-is-a-fault-entry.md`, proposed. "Arises" is the
  edge from absent to present in every option.
  - (a), recommended: every cause that arises is an entry, in the fault
    state or not.
  - (b): only the move into the fault state.
  - (c): a code not yet flagged counts as in (a), the same code again as
    in (b).
- The held text applies (a): a paragraph in A3.5 "Entry". Each entry
  sets its flag, adds 1 to `fault_<code>`, counts in TRIP_COUNT as the
  table and the paragraph above Table A3-2 say, restarts the 10 s
  hold-off, and counts toward escalation. FAULT_CODE keeps the first
  cause, and each entry is logged.
- T-A3-87 is new, on the reference model, with four cases (a) to (d). A
  CHANGELOG Decisions entry goes with it.

## Checks made here

- Range: ancestor ok, 0 merges, author and committer on8st. The leak
  scan of the diff and the message is clean, with 0 stock words. No
  hardware fact.
- The options and the recommendation are the ones I gave, with the edge
  rule in every option, as I asked.
- **T-A3-87's figures follow the text:**
  - (a): a second reader inside the fault gives fault_9 +2 and
    TRIP_COUNT +2. That is 1 for the first input (0156) and 1 for the
    second input's own entry (the eb6f98bd sentence, under (a)). Code 9
    is class 2, so FAULT_CLEAR is rejected throughout.
  - (b): entries at t0 and t0 + 5 s, the condition gone from t0 + 6 s.
    A clear at t0 + 10.1 s is only 5.1 s after the latest entry, so it
    is rejected. At t0 + 15.1 s it is accepted. Both are right.
  - (c): T4 held 20 s is one arising.
  - (d): the third edge of code 3 makes it class 2, as A3.5
    "Escalation" says (the third entry of the same class-1 code since
    power-on).
- **Safety:** every effect of (a) goes in the safe direction. A new
  cause always restarts the hold-off, a recurring class-1 cause
  escalates, and nothing re-arms.

## Notes (no finding)

N1. "Absent" should be defined per cause. For a threshold cause, say
that it is absent once its condition is gone as "Clearing" defines it.
For PA_OVERTEMP that is below T4 minus the hysteresis, which T-A3-87 (b)
and (d) already use. Without that, a temperature dithering around T4
would arise at every crossing and escalate within seconds. That is the
safe direction, but it is not what the test assumes.

N2. "An entry inside the fault state has no further effect (the radio is
already unkeyed and disarmed)" reads as if nothing follows, yet escalation
to class 2 is an effect. Write "no further action on the outputs", or
name escalation as the exception.

Cleared spec head stays eb6f98bd. 34a90af1 is cleared as a held draft.
