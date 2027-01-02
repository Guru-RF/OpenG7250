# HIS gate review 629: spec, held branch spec/read-period, 92975321..909d3675

Range: one commit on the local branch spec/read-period, held, on the
last cleared spec head 92975321. Reviewed read-only from a local fetch.
It rewrites fa89d256, which was never pushed, as decision 0159 after
review 628.

Verdict: **FINDINGS: one (F1), to fix before the draft goes to ON8ST.**

## What changed

- `decisions/0159-sensor-read-period-a-maximum.md`, proposed. It sets
  out three options:
  - (a), recommended: a maximum while armed or keyed, under any load,
    with no periodic read between sessions or while unarmed (0090);
  - (b): a maximum in every state;
  - (c): nominal, as measured.
- The held text applies (a): Annex P Table P-4's P-SEN-2 field,
  measurement-protocols section 3 step 1 (measured armed and keyed under
  the flood or DDC0 192 beside the DUC stream, the declared value at
  least the largest age seen), and a CHANGELOG Decisions entry.

## Checks made here

- Range: ancestor ok, 0 merges, author and committer on8st. The leak
  scan of the diff and the message is clean, with 0 stock words. No new
  id, and no hardware fact: P-SEN-2 stays pending HIS-11.
- Options (a) to (c) are the ones I set in 628 N1. The protocol now
  says how each is measured under load. The "against" under (a) names
  the unarmed judging of missing and out of range.

## F1 (important): option (a) leaves "RF while not keyed" without a read bound where it is judged

Table A3-2's row "RF while not keyed" (forward power above the P-SEN-3
threshold while no RF is commanded, after `t_blank`) acts as `FAULT`
within 10 ms (design value). Its text limits it by "RF commanded", not
by the arm: it holds in every state in which sensors are judged, which
is with `tx` bit 4 = 1, armed or not.

Under (a) item 2, no periodic read is required while unarmed, so in that
state the row's 10 ms rests on no declared read period. This is the row
that catches RF from a fault: a PA or FPGA fault, or a stuck bias. Such
a fault does not wait for an arm.

The "against" under (a) names missing and out of range unarmed, but not
this row.

Failure scenario:
- `tx` bit 4 = 1, in a session, unarmed.
- A fault makes forward power appear with nothing commanded.
- The firmware reads on demand only, so the next read comes at its own
  pace: seconds, or never while nothing asks.
- The row acts late or never, and the spec and the build's declared
  P-SEN-2 both still read as met.

Fix, one of:
- (a) with an exception: while `tx` bit 4 = 1, the sensors of every row
  judged unarmed (at least forward power for "RF while not keyed") keep
  the declared read period in every state, in or out of a session. The
  protocol then measures that sensor unarmed too.
- Or state in Table A3-2 that "RF while not keyed" is judged only while
  armed or keyed. That is a change of the row, so it would need its own
  decision. I do not recommend it, since the row exists for faults that
  ignore the arm.

Name the choice in 0159, and list the row in its Consequences.

## Note (no finding)

N1. After F1, the recommendation still reads "(a)". Say in the options
whether (b) then differs from the fixed (a) only for the sensors no
unarmed row uses. If so, the cost argument for (a), core time between
sessions, is smaller than stated.

Cleared spec head stays 92975321. 909d3675 is held with F1 open.
