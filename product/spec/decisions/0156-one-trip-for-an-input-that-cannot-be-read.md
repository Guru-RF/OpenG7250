# 0156 — One trip for an input that cannot be read (0107 item 3 amended)

- Status: accepted (ON8ST, 2027-01-02, (a), relayed by the openg7250 session). Proposed 2026-12-30, from fw-m4's question on its fix for a failed sensor reader,
  relayed by the openg7250 session. Draft by this session; the gate chose "one", as drafted.
  Recommendation: (a); it amends 0107 item 3, so it needs ON8ST's word, put to ON8ST by the
  openg7250 session.
- Date: 2026-12-30
- Builds on: 0107 items 3 and 4 (what counts as a trip; one sample over two thresholds), 0090
  and 0137 (sensor plausibility, P-SEN-2), 0089 (fault classes); the paragraph above Table A3-2
  (an input that cannot be read; gate reviews 573 N1, 575 F1, 590 N1).
- Question for ON8ST: when one sensor reader fails and makes several rows of Table A3-2 act as
  tripped at once, and the row "Sensor plausibility" also enters the fault state with
  `SENSOR_IMPLAUSIBLE` for the same failure, does `TRIP_COUNT` rise by exactly 1, whichever of the
  two unkeys first (yes = (a))?


Applied (2027-01-02, at acceptance): the paragraph above Table A3-2, Table B8-2 `TRIP_COUNT`, T-A3-84 (a), (e), (f) and T-A3-85 (a); `spec/CHANGELOG.md` "Decisions:"; the decision lists (`product-handover.md`, `design-note.md`, the 1.2 version note, `analysis/r1.0-pr-checklist.md` section 1, the release notes section 2); the header's Status line.
## Context

Above Table A3-2, a row whose input cannot be read acts as tripped while armed or keyed. A failed
reader makes many rows unreadable at once (on ADC1: SWR, PA temperature, forward power, supply
voltage, current and RF while not keyed, [HIS] HIS 85). The one unkey carries `LIMIT_SENSOR` (9)
in `TX_STATE`, and `LIMIT_STATUS` bit 16 + *n* is set for every row tripped. Where P-SEN-2 lists
sensors of that reader, the row "Sensor plausibility" also enters the fault state with
`SENSOR_IMPLAUSIBLE`, and the two may come in the same tick (T-A3-84 (a), T-A3-85 (a)).

`TRIP_COUNT` (Table B8-2) counts "limit trips with action `UNKEY` or stronger ..., counted when the
action takes effect: `UNKEY` when it ends a transmission, `FAULT` at every fault entry it causes,
keyed or not" (0107 item 3). Read as it stands, the count depends on the order: if the trip
unkeys first it counts 1 and the fault entry 1 more, so 2; if the fault unkeys first it counts 1
and the trip's unkey ends nothing, so 1. `LIMIT_STATUS`'s "counted as `TRIP_COUNT`" beside one bit
per row also lets one count per row be read. A host or a test cannot tell what to expect.

0107 item 4 already settles the like case within one limit: one sample over two thresholds is one
trip, the strongest, and `TRIP_COUNT` rises by 1.

## Options

### (a) One trip per input that cannot be read (recommended; the gate's choice)

One input that cannot be read is one trip in `TRIP_COUNT`, however many rows it makes act as
tripped. It rises by 1 when the unkey takes effect; where the row "Sensor plausibility" enters the
fault state with `SENSOR_IMPLAUSIBLE` for the same failed reader, that fault entry is the same
trip and is not counted again, whichever unkeys first. Unkeyed, the fault entry alone counts,
once. `LIMIT_STATUS` keeps one bit per row tripped.
- For: one count in either order, so a test can pin it; the principle of 0107 item 4 (one cause,
  one trip). Against: it amends 0107 item 3's "`FAULT` at every fault entry it causes" for this
  one case.

### (b) The trip and the fault counted apart

The trip counts 1 and the `SENSOR_IMPLAUSIBLE` fault entry 1 more, so 2 whenever the fault comes,
even where the fault unkeys first and the trip's unkey ends nothing.
- For: 0107 item 3's fault rule stays as it is. Against: it amends item 3's other half (an
  `UNKEY` counts only when it ends a transmission), and a host reads two trips for one failure.

### (c) One per row

Each row tripped counts.
- For: matches one `LIMIT_STATUS` bit per row. Against: one failure on ADC1 counts six or more,
  against 0107 item 4's principle.

## Recommendation

(a). It gives one count whatever the order, as 0107 item 4 does for one sample over two
thresholds. It needs ON8ST's word, since it amends an accepted decision.

## Decision ((a); accepted)

1. One input that cannot be read (above Table A3-2) is one trip in `TRIP_COUNT`, however many rows
   it makes act as tripped.
2. Where the row "Sensor plausibility" enters the fault state with `SENSOR_IMPLAUSIBLE` for the
   same failed reader, that fault entry is the same trip and is not counted again, whichever
   unkeys first; unkeyed, the fault entry alone counts, once. 0107 item 3 is amended for this case
   only.
3. `LIMIT_STATUS` bit 16 + *n* stays set for every row *n* tripped.

## Cost

- Spec: one sentence above Table A3-2 and a clause in Table B8-2 `TRIP_COUNT` (in the held draft).
- Firmware: one count per failure event, the plausibility fault entry for the same reader folded
  in. Reference model: the same.
- Tests: T-A3-84 (a), (e), (f) and T-A3-85 (a) gain "`TRIP_COUNT` up by exactly 1". No new id.

## Consequences

- Spec: the paragraph above Table A3-2; Table B8-2 `TRIP_COUNT`; T-A3-84, T-A3-85.
- Decisions: 0107 item 3 read with this amendment.

## Sources

- Spec Table A3-2 and the paragraph above it, Table B8-2 `TRIP_COUNT` and `LIMIT_STATUS`, A3.5;
  T-A3-84, T-A3-85; decisions 0107, 0089, 0090, 0137; gate reviews 573 N1, 575 F1, 590 N1;
  fw-m4's question, relayed by the openg7250 session, 2026-12-30.
