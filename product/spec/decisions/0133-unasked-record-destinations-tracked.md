# 0133 — How many destinations or sources a per-address limit tracks

- Status: accepted (ON8ST, 2026-12-09, "akkoord met al je voorstellen": (a), relayed by the
  openg7250 session); proposed 2026-12-09. From fw-m2 on fw 5e7b888a, relayed by the
  openg7250 session; reading by this session the same day.
- Date: 2026-12-09
- Builds on: B4.4 item 2 (the unasked record, left out only if one went to the same destination
  less than 1 s before), B11.14 (rate limits against amplification), A2.4 (takeover), 0022 §49;
  Annex X3 T-B4-15.
- Question for ON8ST: may the radio track the unasked record's 1 s limit for a bounded number of
  destinations (at least 4), and leave the record out for a further destination while all
  tracked ones are within 1 s; and may it track the management channel's per-source reply limit
  in a bounded table, the sources it does not track sharing one window (yes = (a))?
- Extended 2026-12-09 to the management channel's per-source limit (A1.10), from fw-m2's review
  R1 and R2, relayed by the openg7250 session.

Applied (2026-12-09, at acceptance, 2c788eb): B4.4 item 2 (at least 4 destinations) and A1.10 (at
least 16 sources, the shared window).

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

The management channel has the same shape (fw-m2's review R1 and R2). A1.10 limits replies to 20 per
second per source IP address and port, so requests are dropped only above that. fw tracks the
sources in a bounded table; once it is full, a new source has no window of its own. fw shares
one 20 per second window among all untracked sources. Under a flood of many sources, a source
under its own 20 per second can then lose replies, against A1.10's per-source wording. Dropping
every untracked source would be stricter. Giving each one an unlimited allowance would undo the
limit. The total caps of A1.10 (100 replies per second, of these 50 identification) bound the
whole channel in any case.

## Decision ((a), accepted 2026-12-09)

1. B4.4 item 2 gains: the radio tracks the limit for at least 4 destinations. A destination not
   tracked, while every tracked one had an unasked record less than 1 s before, is treated as
   if it had one too: the record is left out, and the host reads it with `CAP_REQUEST`. A tracked
   entry older than 1 s is free for a new destination.
2. A1.10 gains: the radio tracks the per-source reply limit for at least 16 sources (fw's table
   holds 16, as relayed by the openg7250 session, 2026-12-09; more than the 4 challenges of A1.10
   "Challenge per host", since reads need no challenge and a host may read from several ports).
   Sources it does not track share one
   window of 20 replies per second. So a source under 20 per second may lose replies only while
   more sources than the table holds are sending at once (a flood). The drops count in
   `mg_rate_drop`, and the total caps stay as they are.
3. T-B4-15 and T-A1-26 are unchanged. No new test: the cases need five owners within 1 s, or
   more management sources than the table holds.

Note (2026-12-10, fw-m2's U1 on fw/v2-m1 4b00083e): item 1's floor stays at least 4 tracked
destinations. A radio MAY add one shared entry for the untracked ones, as item 2 does for the
management channel: at most one unasked record per second to all untracked destinations together.
A record left out is not sent later; each destination still gets at most one per second. B4.4
item 2 says so.

## Alternatives considered

- (b) Evict the oldest entry: every new destination gets its record, but a destination can get
  two within 1 s once more than 4 owners alternate, which is the multiplication B11.14 limits.
- (c) Keep "only if" and require a time per destination without a bound: unbounded memory for a
  flood case.
- (d) One global limit (one unasked record per 1 s in total): simpler, but a legitimate takeover
  right after another session start would lose its record.
- For the management table: (e) drop every untracked source: stricter, and a legitimate host
  arriving during a flood gets nothing; (f) evict the least recently used source: a spoofer
  cycling sources resets its own window, so the per-source limit no longer bounds it.

## Cost

- Spec text: one sentence in B4.4 item 2, one in A1.10.
- Firmware: none for B4.4 (5e7b888a); for A1.10 the shared window fw is building.

## Consequences

- Applied as above. fw's 5e7b888a and its shared window conform.

## Sources

- Spec B4.4 items 1 and 2, A1.10 (per-source limit, total caps, challenge per host), B11.14,
  A2.4; decisions 0022 §16, §49, §71; Annex X3 T-B4-15, T-A1-26; Table M-6 `mg_rate_drop`;
  fw-m2's note on fw 5e7b888a and review R1 and R2, relayed by the openg7250 session (2026-12-09).
