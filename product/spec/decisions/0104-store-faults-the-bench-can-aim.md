# 0104 — Store faults the bench can aim at: a store map and a compaction log line

- Status: accepted (ON8ST, 2026-12-05, "accept every proposed decision as the answer sheet recommends", relayed by the openg7250 session); proposed 2026-11-30. From `analysis/m5-skips-fw-de0c2e0.md` (T-A1-92),
  on a bench skip relayed by the openg7250 session.
- Date: 2026-11-30
- Builds on: 0065 (store writes, ECC errors), 0069 (the old secret in flash), 0072 (C-3 at a
  start); A1.6 "Store writes" ("encoding and places the firmware's choice").
- Question for ON8ST: does every firmware build ship a store map, and does the firmware log each
  compaction with its cause, as below (yes = (a))? Two causes were added to item 2 on
  2026-11-30, and item 4 (which builds log which causes) on 2026-12-01, after 0104 went on the
  list.

## Context

A1.6 leaves the encoding and places of the store's numbers, commit words and records to the
firmware. T-A1-92 and T-A1-86 ask for faults at those places: G-1's commit word unreadable in both
places, a fall-back whose C-3 record is unreadable, a cut while a commit word is programmed. T-A1-92
also asks for a compaction "when the live sector is full", which only the firmware can see. A
black-box bench can neither aim the fault nor tell why a compaction ran, so these cases are
skipped in every run.

## Decision (proposed default, (a))

1. **Store map.** Every firmware build ships, next to its packages (`.g7pk`, 0071), a store map:
   a text file that names, for the store format of that build, where in a generation the number,
   its second place, the commit word and the C-3 record lie, and how a record is framed. It is a
   build output, read by the emulator's fixtures only. It is not part of the network interface,
   and the radio never reads it.
2. **Compaction log line.** Every compaction is logged (A1.7) with its cause, one of:
   `store: compaction (C-3)`, `store: compaction (sector full)`, `store: compaction (stale secret)`,
   `store: compaction (factory reset)`, `store: compaction (calibration cleared)` (the compaction
   of `CLEAR_CALIBRATION`, A1.12 item 1), and, in a test build only, `store: compaction (forced)`
   (a compaction the bench asks for; a release build never logs it). The words are fixed; a later
   cause adds a word. Where one compaction has two causes, the line names the first in this list.
   (Amended 2026-11-30, before acceptance, from fw-m2's prepared branch: the first text had only
   the first four causes, and `CLEAR_CALIBRATION` and a test build's forced compaction fit none.)
3. The layout stays the firmware's choice (A1.6). The map only describes it.
4. **Builds** (added 2026-12-01, before acceptance, on fw's review of prep/all2). Every build,
   release included, logs the first five causes of item 2 whenever they occur. Only a test build
   can force a compaction. Its trigger is the build's own (a fixture hook or a test-build
   command), outside the network interface, and fw names it beside the store map. A release
   build has no such trigger, no command, fixture hook or other path that forces a compaction,
   so `store: compaction (forced)` never appears in its log, and a release that logged it would
   fail T-A1-92.

## Alternatives considered

- (b) Leave these cases to the firmware's own tests: the places and the fill level are internal,
  as "every fault vector points to the handler" is a firmware build check, not a conformance test
  (A3.6). T-A1-92 and T-A1-86 then drop the cases that need the places.

## Cost

- Firmware build: one generated file per build. Firmware: one log line per compaction.
- Bench: a fixture that reads the map.

## Consequences

- Spec A1.6 "Store writes" (the map named as a build output), A1.7 (the log line), T-A1-86 and
  T-A1-92 (the cases name the map; "sector full" is judged by the log line).

## Sources

- Spec A1.6, A1.7, A3.6, T-A1-86, T-A1-92; decisions 0065, 0069, 0071, 0072.
