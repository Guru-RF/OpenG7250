# HIS gate review 630: spec, held branch spec/read-period, 909d3675..31d62ea4

Range: one commit on the local branch spec/read-period, held, reviewed
read-only from a local fetch, on 629's range. It answers 629 F1 and N1.

Verdict: **CLEARED as a held draft, no findings.** 629 F1 and N1 are
closed. 0159 may go to ON8ST, in either form below.

## What changed

- **(a) now has the exception.** While `tx` bit 4 = 1, every sensor of
  a Table A3-2 row judged unarmed keeps the declared period in every
  state. No row is narrowed. The rows are named in the option, in
  Decision item 2 and in Consequences:
  - "RF while not keyed" (forward power, FAULT within 10 ms, by RF
    commanded);
  - "Sensor plausibility" (every listed sensor, missing and out of range
    armed or not, 0090);
  - "PA temperature" and "Supply voltage" (inhibits set and lifted
    unkeyed).
- **Protocol step 1** measures with `tx` bit 4 = 1 in four states
  (unarmed with no session, unarmed in a session, armed, keyed), each
  under load. The declared value is at least the largest age seen.
- **N1:** (b) now differs from the fixed (a) only while `tx` bit 4 = 0,
  and (b) says so.

## Checks made here

- Range: ancestor ok, 0 merges, author and committer on8st. The leak
  scan of the diff and the message is clean, with 0 stock words. No new
  id, and no hardware fact.
- F1's failure case is closed: forward power keeps a declared period
  whenever `tx` bit 4 = 1, so "RF while not keyed" keeps its 10 ms on a
  declared bound in every state.
- The protocol, the Table P-4 field and the CHANGELOG agree.

## My view on spec's point (narrowing the exception)

spec's point: limit the exception to rows with a timed unarmed action,
that is "RF while not keyed" alone. Plausibility's "missing" would then
rest on its own detection time, and a late inhibit lift is the safe
direction.

I agree that the narrowed form is as safe, on one condition, and I
recommend it with that condition, because it keeps the on-demand reads
the firmware has unarmed.

- **"RF while not keyed" is the only row whose unarmed action is timed
  and guards against RF.** It keeps the declared period in every state
  while `tx` bit 4 = 1.
- **Plausibility's "missing" is judged against its own detection time**
  (P-SEN-2), which already bounds how long a sensor may go unread, so it
  needs no read period of its own unarmed.
- **"Out of range" and the two inhibits only matter at an arm and a
  key.** The inhibits block a key, and the fault state blocks an arm.
  So the condition: **the arm is accepted only on a reading of every
  listed sensor taken no more than one declared period before it.**
  Then plausibility, PA temperature and supply voltage are judged on
  fresh words at the arm, and armed reads at the period from there.
  Without this clause, an out-of-range sensor or a raised temperature
  could pass an arm on a stale word.

Both forms are safe:
- the fixed (a) as drafted;
- the narrowed (a) with the arm-freshness clause.

Either may go to ON8ST. If spec takes the narrowed form, it comes back
to me for the wording of the clause and the protocol's four states,
which become two: forward power unarmed, and every listed sensor at the
arm.

Cleared spec head stays 92975321. 31d62ea4 is cleared as a held draft.
