# 0157 — A floor for the DUC FIFO capacity while keyed (P-TIM-2)

- Status: accepted (ON8ST, 2027-01-02, (a), relayed by the openg7250 session). Proposed 2027-01-02, from openg7250's item on port 1029's socket buffer and the lead
  of the host's I&Q (gap G2). Draft by this session. Recommendation: (a). It sets a bound on an
  Annex P value that 0022 §63 and 0124 left open, so it needs ON8ST's word, put to ON8ST by the
  openg7250 session.
- Date: 2027-01-02
- Builds on: 0022 §63 (the DUC FIFO while unkeyed, 4800 samples, 25 ms; while keyed up to its
  capacity, pending hardware), 0124 (the measurement build's provisional capacity: the unkeyed
  depth), 0141 (DUC I&Q bursts), 0145 (c) and 0148 (the 5 ms lead of the DDC0 slot), 0053
  (Table B2-2: port 1029 holds two packets); B10.7 "Lead of the DUC I&Q" (held draft).
- Question for ON8ST: must every build's DUC FIFO hold at least 4800 samples (25 ms at 192 ksps)
  while keyed, as it does unkeyed (yes = (a))?


Applied (2027-01-02, at acceptance): B10.7 "DUC FIFO while unkeyed" and "Lead of the DUC I&Q", Annex P Table P-1 and the P-TIM-2 encoding row; `spec/CHANGELOG.md` "Decisions:"; the decision lists (`product-handover.md`, `design-note.md`, the 1.2 version note, `analysis/r1.0-pr-checklist.md` section 1, the release notes section 2); the header's Status line.
## Context

B10.7 "DUC FIFO while unkeyed" bounds the FIFO unkeyed: at most 4800 samples, 25 ms at 192 ksps,
20 packets. While keyed "the FIFO holds what the host sends up to its capacity, pending hardware
(P-TIM-2; HIS-18)". Annex P gives P-TIM-2's capacity as "u32, samples, above 0", with no floor.
Only the measurement build has a value, the unkeyed depth (Annex P "Measurement build"; 0124).

The lead rules rest on that capacity without saying so. 0145 (c) chose N = 5 ms as "below the
FIFO's keyed capacity". B10.7 item 1 and 0148 need the FIFO to reach 5 ms keyed. T-B10-55's
second half, T-B10-58 and T-A3-81 put the host's I&Q at least 10 ms ahead at the key, and the key
takes the unkeyed FIFO as it stands. A build whose keyed capacity were below 10 ms would discard
whole packets at the key (B11.7) and fail those rows through no fault of the host. A build below
5 ms could never take a DDC0 slot keyed, so `ddc0_keyed_max` 48 could never be shown.

The socket does not help: port 1029 holds two packets, 2.5 ms (Table B2-2, fw/v2-m4 08fa2302's
socket table), and the firmware must empty it within 2 ms (B10.7 "DUC I&Q bursts").

## Options

### (a) Keyed capacity at least the unkeyed depth, 4800 samples (recommended)

P-TIM-2's capacity is at least 4800 samples. The FIFO that holds 25 ms unkeyed keeps at least
that room keyed.
- For: the FIFO exists at that size already (B10.7 binds it unkeyed), so no build needs more
  RAM than it has; every lead figure of B10.7, 0145 and 0148 and every test row lies well below
  it; it matches the measurement build's provisional value (0124), so nothing changes there.
- Against: it rules out a keyed FIFO smaller than the unkeyed one. No reason for such a build is
  known.

### (b) Keyed capacity at least what the rules need, 2160 samples (11.25 ms)

The test rows' 10 ms lead and one packet of 240 samples.
- For: the smallest floor that keeps every present rule and row lawful. Against: it ties the floor
  to today's figures; a later lead above 10 ms would need this decision amended, and it leaves the
  unkeyed and keyed depths apart for no known gain.

### (c) No floor; the lead figures depend on P-TIM-2

Each lead rule and row holds only where P-TIM-2 allows it. A build below 5 ms would show
`ddc0_keyed_max` 0.
- For: no bound on an Annex P value before HIS-18. Against: a host cannot know from the spec what
  lead is lawful. T-B10-55, T-B10-58 and T-A3-81 would each need a condition on the build's value.

## Recommendation

(a). It costs nothing a build does not already hold, and it makes every lead figure lawful on
every build.

## Decision ((a); accepted)

1. While keyed, the DUC FIFO holds at least 4800 samples (25 ms at 192 ksps), the unkeyed depth of
   B10.7 "DUC FIFO while unkeyed". P-TIM-2's capacity is at least 4800.
2. The exact capacity above that stays pending hardware (P-TIM-2; HIS-18). So does the underrun
   time.
3. P-TIM-2 is a board value (Table P-1), built into the image, never set over the management
   channel: a build whose capacity is below 4800 does not meet this spec. Its encoding row reads
   "at least 4800" in place of "above 0".

## Cost

- Spec: B10.7 "DUC FIFO while unkeyed" and "Lead of the DUC I&Q", one clause
  each; Annex P Table P-1 and the P-TIM-2 encoding row, "at least 4800".
- Firmware: none known. A build keeps the unkeyed FIFO's room while keyed. Reference model: the
  same.
- Tests: no new id. T-B10-55, T-B10-58 and T-A3-81 become lawful on every build.

## Consequences

- Spec: B10.7, Annex P P-TIM-2 (Table P-1 and the encoding row).
- Decisions: 0022 §63 and 0124 read with this floor; 0145 (c)'s "below the FIFO's keyed capacity"
  holds by rule.

## Sources

- Spec B10.7 ("DUC I&Q bursts", "Lead of the DUC I&Q", "DDC0 beside a DUC stream", "DUC FIFO
  while unkeyed"), B11.7, Table B2-2, Annex P "Measurement build", Table P-1 and the P-TIM-2
  encoding row; T-B10-55, T-B10-58, T-A3-81; decisions 0022 §63, 0053, 0124, 0141, 0145, 0148;
  fw/v2-m4 08fa2302 (the socket table, port 1029 at 4 KB); openg7250's item, 2027-01-02.
