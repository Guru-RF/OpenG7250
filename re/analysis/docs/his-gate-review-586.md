# HIS gate review 586: spec/draft 0d64b832..98db4cc7 ((b) and (c) of my choice (2) on 585)

Verdict: **FINDINGS**, one finding. Cleared spec/draft head stays 0d64b832. 36639bc1 (0155) is held on top and is not reviewed here.

## Range
- 0d64b832 is an ancestor of origin/spec/draft 98db4cc7. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+7 -2): spec/CHANGELOG.md and spec/network-interface.md.
- Saved in .work/clean-room/r586/.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- spec's rv (as reported): lint 0, 612 ids, trace 0, regmap 0, scan clean.

## Content
- **T-A3-85 (a)**, my (b): reason 4 with id 9 (the trip), or reason 5 (SENSOR_IMPLAUSIBLE), whichever unkeys first; in both cases LIMIT_STATUS bit 16 + 9 set within the bound. That is what I asked for.
- **T-A3-84 (a)**: the same, naming the sensors P-SEN-2 still lists (PA temperature, supply, current). With reason 4 it also requires bit 16 + 2 and each other row the reader serves.
  - Keep that clause. With reason 4 the trip ran, so SWR's row must show tripped. With reason 5 only bit 16 + 9 is required, which is right, because the other rows' bits may follow later.
- **T-A3-84 (e)**, my (c): a failed reader none of whose sensors P-SEN-2 lists, so only the trip acts.
  - RF off within 10 ms of the detection.
  - Reason 4 with id 9 required; reason 5 fails the case.
  - Bit 16 + 9 set.
  - No SENSOR_IMPLAUSIBLE and no fault: right, it is what isolates the trip.
  - The next PTT neither keys nor is latched while the reader stays failed.
- The CHANGELOG has one Editorial line. No new id.

## F1: (e)'s "once the model's reader reads again a new PTT edge keys with no reset"
- In 575 I accepted "not latched ... while the input stays unreadable" on the reading that a firmware which marks a failed reader failed until a reset keeps the input unreadable by its own choice. That is the safe direction, and it is fw-m4's design: B's three failed tries mark ADC1 Failed, and C refuses keys until a reset.
- (e)'s last clause requires the firmware to read the reader again and key with no reset once the model's converter works. So a firmware that keeps a reader it saw fail three times marked failed until a reset fails (e). That firmware is the stricter one.
- The clause also goes beyond the paragraph above Table A3-2, which asks only that the refusal is not latched while the input stays unreadable. It does not say the firmware must retry a failed reader.
- **Fix.** Either drop the clause, or make it conditional: "a firmware that reads that reader again: once it reads, a new PTT edge keys with no reset; a firmware that keeps the reader marked failed until a reset refuses until then (the input unreadable by its choice)". In either form the refusal must not be latched beyond what the reader's state explains, so a firmware cannot refuse forever with the reader reading.

## Clean-room
Spec text on our own firmware's behaviour. No hardware value, no stock behaviour.
