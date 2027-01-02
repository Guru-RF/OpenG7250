# HIS gate review 625: spec, local branch spec/settle-point, fe3e5fe9..17cb75cf

Range: one commit on the local branch spec/settle-point, not pushed, on
top of the last cleared spec head fe3e5fe9. Reviewed read-only from a
local fetch. It answers 621 N1.

Verdict: **CLEARED, no findings. Editorial, no decision needed.** Spec
may push it to spec/draft.

## What changed

- **A3.9a item 2.** The settle runs since the last relay change, now
  "counted from the command of the last relay commanded (as item 3a), the
  T/R relay of item 4 included".
- **A3.9a item 4.** Where the key's first steps are commanded with the
  band relays inside the one settle, that settle runs from the later of
  the band relay command and the T/R relay command, whichever is written
  last. The bias settle runs beside it from the bias write, and the step
  ends when the later of the two has ended.
- A CHANGELOG entry under Editorial.

## Editorial or decision

Editorial. Item 2 already said "since the last relay change", and the T/R
relay is a relay of the RF path (item 4 lists it among the first steps).
So the settle running from the later of the two commands is what item 2
says literally; item 4's "inside the one settle" now says from which
point.
- Item 3a already counts from the relay command, so "from the command"
  follows it.
- No new MUST, no bound moved, no test changed.
- The reading chosen is the stricter, safe one: no key before the T/R
  relay has had its settle. 08fa2302 meets it: RF on 20.85 ms after the
  T/R step, 21.30 ms after the band latch, with t_settle 20 ms (l08c).

No other reading leaves a compliant firmware in breach of a rule it met
before. A firmware that keyed t_settle after the band command while its
T/R command came later would already break item 2 as written.

## Checks made here

- Range: ancestor ok, 0 merges, author and committer on8st. The leak
  scan of the diff is clean; the one message hit, "bias", is the spec's
  own term. 0 stock words.
- **No hardware fact.** t_settle stays P-RF-2, pending HIS-07. The text
  applies the one t_settle to the T/R relay, as item 2 always did.
- Item 4's other clauses are unchanged: release before the settle ends,
  the pins back in unkey order, and a relay commanded back only after its
  own settle.

## Notes (no finding)

N1. Item 3's bounded wait is `t_rf_off` + `t_settle` from the edge (plus
`t_step` after an unkey). With the settle from the later of the two
commands, a firmware's gap between the band and the T/R command eats into
that bound. It is 0.45 ms on 08fa2302, inside the bound's slack, but the
bound now also covers that gap. T-A3-52's judged bound (on RF on, since
621) is then a real check of it. If a later design puts the T/R command
well after the band command, the spec should name the largest gap that
item 3's bound allows, or count item 3's bound from the later command.
It is not needed now.

N2. Whether the T/R relay's settle equals the band relays' (one t_settle
for both) is a hardware question within HIS-07. Until it is answered, one
P-RF-2 value covers both, as now.

Cleared: 17cb75cf, for push to spec/draft.
