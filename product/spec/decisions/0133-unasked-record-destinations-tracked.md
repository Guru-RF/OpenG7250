# 0133 — How many destinations the unasked record's limit tracks

- Status: proposed 2026-12-09 (not accepted). From fw-m2 on fw 5e7b888a, relayed by the
  openg7250 session; reading by this session the same day.
- Date: 2026-12-09
- Builds on: B4.4 item 2 (the unasked record, left out only if one went to the same destination
  less than 1 s before), B11.14 (rate limits against amplification), A2.4 (takeover), 0022 §49;
  Annex X3 T-B4-15.
- Question for ON8ST: may the radio track the 1 s limit for a bounded number of destinations (at
  least 4), and leave the record out for a further destination while all tracked ones are within
  1 s (yes = (a))?

## Context

B4.4 item 2 leaves the unasked record out "only if an unasked record went to the same
destination IP address and port less than 1 s before". That needs one time per destination. fw
keeps the times of up to 4 destinations. A fifth new destination that starts a session or takes
over while all four were sent to less than 1 s before is left out, although it had no record:
against "only if". Evicting the oldest of the four instead could send a second record to the
evicted destination within 1 s: against the per-destination limit that T-B4-15 judges.

Five different owners within 1 s need five session starts or takeovers within 1 s: a takeover
storm, which is what the limit is for (B11.14). A host that misses the unasked record can read
it at any time with `CAP_REQUEST` (B4.4 item 1).

## Decision (proposed default, (a))

1. B4.4 item 2 gains: the radio tracks the limit for at least 4 destinations. A destination not
   tracked, while every tracked one had an unasked record less than 1 s before, is treated as
   if it had one too: the record is left out, and the host reads it with `CAP_REQUEST`. A tracked
   entry older than 1 s is free for a new destination.
2. T-B4-15 is unchanged (two hosts). No new test: the case needs five owners within 1 s.

## Alternatives considered

- (b) Evict the oldest entry: every new destination gets its record, but a destination can get
  two within 1 s once more than 4 owners alternate, which is the multiplication B11.14 limits.
- (c) Keep "only if" and require a time per destination without a bound: unbounded memory for a
  flood case.
- (d) One global limit (one unasked record per 1 s in total): simpler, but a legitimate takeover
  right after another session start would lose its record.

## Cost

- Spec text: one sentence in B4.4 item 2.
- Firmware: none; 5e7b888a already does (a).

## Consequences

- If accepted: the sentence above. Until then fw keeps 5e7b888a's behaviour, which is (a).

## Sources

- Spec B4.4 items 1 and 2, B11.14, A2.4; decision 0022 §49; Annex X3 T-B4-15; fw-m2's note on fw
  5e7b888a relayed by the openg7250 session (2026-12-09).
