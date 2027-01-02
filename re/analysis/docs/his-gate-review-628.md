# HIS gate review 628: spec fa89d256 on spec/draft 92975321 (local, not pushed)

Range: one commit on the product clone's local spec/draft, reviewed
read-only from a local fetch, from the last cleared spec head 92975321
(review 627).

Verdict: **not editorial; a decision point for ON8ST.** There is no
finding in the text. It should go to ON8ST as a proposed decision,
marked proposed and held, with the state scope added (N1). Do not push
it to spec/draft as editorial.

## What changed

Annex P Table P-4, P-SEN-2's read period becomes "(u32, us; the longest
time between two reads of that sensor, under any load, A3.10)", with a
CHANGELOG entry citing measurement-protocols section 3 and fw-m4's
question: 10.3 ms between readings between sessions, against the 10 ms
placeholder.

## Why it is a decision

- **Before,** the field was a read period, and Table P-1 says "Sensor
  read rates". measurement-protocols section 3 measures it as "the
  largest age seen (it approaches the period from below, at 1 ms
  sampling)" in normal running, and 3-b checks that it is stable over a
  run. That is a nominal period, measured.
- **After,** it is a worst-case bound "under any load". That is a new
  obligation on every build against the calibration set's value, because
  the firmware must then never exceed the declared period under any
  load. It also changes what a measured value means: the protocol's
  number becomes a lower bound on what the field must hold.
- **Several rules rest on the field.** The detection rule ("at most one
  read period late"), the response figure ("the 10–90 % rise time plus
  the read period") and the stuck time (Table P-1, "the set value also
  gives the time after which a sensor counts as stuck") all use it. Under
  the new meaning each becomes a worst-case figure, which is safer, but
  a 10 ms placeholder that reads at 10.3 ms now breaks the spec where
  before it met it.

A change that can move a build from meeting the spec to breaking it,
through a board value's meaning, is ON8ST's to decide, not editorial.

## Checks made here

- Range: ancestor ok, 0 merges, author and committer on8st. The leak
  scan of the diff and the message is clean, with 0 stock words.
- No hardware fact. P-SEN-2 stays pending HIS-11.
- The safety direction of the new reading is right: a worst-case read
  period makes the detection and response figures conservative.

## N1, for the proposal

State when the bound applies. The CHANGELOG says that between sessions
the spec asks for no periodic read, and fw-m4's 10.3 ms comes from
there. Table P-1 says sensors are read but not used for limits while TX
is disabled (0090). So the options are:
- (a) the read period is the longest time between two reads under any
  load, while armed or keyed (the states where the limits use the
  readings). Outside them no periodic read is required. This is my
  recommendation: it is the safe reading where it matters, and it leaves
  between-session reads free.
- (b) the same bound in every state.
- (c) the period stays nominal as measured, with the under-load margin
  carried by the response and detection figures' own A3.10 bounds.

Whichever is chosen, say how measurement-protocols section 3 measures it:
under load for (a) and (b), and what the 3-b stability check then means.

Cleared spec head stays 92975321. fa89d256 is held as a proposed
decision.
