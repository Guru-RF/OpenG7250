# 0110 — The stream reason on a slow link

- Status: accepted (ON8ST, 2026-12-05, "accept every proposed decision as the answer sheet recommends", relayed by the openg7250 session); proposed 2026-12-01. From a test-bench question (tb, on spec/draft
  c00765e).
- Date: 2026-12-01
- Builds on: 0042 addendum (stream reason order), 0004 point 9 and 0020 §20 (link below
  100 Mbit/s), 0022 §73 item 7 (the answer on a slow link).
- Question for ON8ST: on a link below 100 Mbit/s, does `STREAM_STATUS` read reason 8 (link)
  in every stream byte, with 8 placed before 9 in the order (yes = (a))?

## Context

B5.8: on a link below 100 Mbit/s "a run bit makes no owner and starts no stream", and the
G7250 "MUST answer each High Priority packet with the run bit set, and each `CAP_REQUEST`,
with a register packet holding `LINK_STATUS` (refusal reason 1) and `STREAM_STATUS` (reason
8)". Table B8-3, from 0042's addendum: where several reasons apply, the byte carries the first
in the order "10, 9, 8 (radio-wide), …". On a slow link no run is in force, so reason 9 (run
bit clear) applies too and, by that order, every byte reads 9, not 8. The reference model gives
9. The two texts cannot both hold, at least for a `CAP_REQUEST` from a host that has sent no run
bit.

## Decision (proposed default, (a))

1. The radio-wide part of the order becomes 10, 8, 9: update in progress, then link below
   100 Mbit/s, then run bit clear.
2. On a link below 100 Mbit/s every stream byte of `STREAM_STATUS` therefore reads 8 (unless an
   update is in progress, 10), whatever the run bit, so the answer of B5.8 tells the host why
   no stream starts. On a link of 100 Mbit/s or more reason 8 never applies, and nothing
   changes there.

## Alternatives considered

- (b) Keep the order 10, 9, 8; B5.8's answer carries reason 9, and its text changes. The host
  then learns the cause only from `LINK_STATUS` and the record field `link`.

## Cost

- None beyond the text; the order is a table row.

## Consequences

- Spec Table B8-3 (stream reason order), B5.8 (every stream byte), test T-B5-12 (the bytes read
  8, also for a `CAP_REQUEST` before any run bit).

## Sources

- Spec B5.8, Table B8-2 `STREAM_STATUS`, Table B8-3; decisions 0004, 0020 §20, 0022 §73 item 7,
  0042 addendum.
