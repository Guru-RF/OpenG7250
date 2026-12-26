# HIS gate review 382: spec/draft 9e6b6b85..3ebdd170

Verdict: **FINDINGS**: two (F1 and F2), both in the new A3.6 sentence's text, and both traceability or consistency. The intent (point 4, review 380) is right. The cleared spec/draft head stays 9e6b6b85.

## Range
- 9e6b6b85 is an ancestor of origin/spec/draft 3ebdd170. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+13): spec/network-interface.md (A3.6, after Table A3-6b) and spec/CHANGELOG.md.
- Saved in .work/clean-room/r382/.
- openg7250 reports ff, lint 0 of 609, trace 0 and scan clean.

## Scans
- Diff token scan: PA10 and PB14, which are cleared HIS names, and two "[HIS] HIS 85" tags. One of those tags is F1.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
- **The sentence.** PA10 counts as chain A's word: it comes after the three T/R lines, in a later write, at every run-time return to the safe state while the TX path is open, after RF is gone (A3.9a items 1 and 5). The start keeps the reset order.
  - This is point 4's answer as I gave it in 380.
  - It is consistent with A3.9a item 4 and with the paragraph just before it, which says no relay of A3.9a moves until all three lines are back.
- **The backstop** (A3.6 "Stall while keyed") "moves no T/R relay or chain A output". So the sentence does not touch it, and nothing more is needed there.

## Findings
- **F1. A firmware order is tagged as the HIS's.**
  - The sentence and the CHANGELOG read "[HIS] HIS 85's reset order (PB14 first, then the output enables, PA10 before the lines)".
  - HIS 85 "Safe state at reset" fixes one order only: PB14 low is "the first RF-section step, before any other RF-section pin". For the T/R lines, PA10 and PH10 it gives safe levels, not an order. I said so in 380.
  - "Then the output enables, PA10 before the lines" is the firmware's choice (apply_at_reset). It is lawful at the start, because nothing is transmitting there. But it is not a HIS fact, and a [HIS] tag on it is a wrong trace.
  - Fix: "[HIS] HIS 85's reset rule (PB14 first) is kept at the start (A3.6 "From when"); the order of the other pins there is free, as no transmission precedes it", or name it as the firmware's order without the [HIS] tag.
- **F2. The unexpected stop is not excepted.**
  - The sentence covers "every return to the safe state at run time while the TX path is open … after RF is gone".
  - A3.6 "Unexpected stop of the firmware" (0075) requires the RF control pins at their safe levels "no later than 20 µs after the fault is taken or the stop is called, before anything else". That is a run-time return with the TX path possibly open, and it cannot wait for RF gone (`t_rf_off`, tens of ms).
  - As written, the two rules contradict each other for a fault while keyed. openg7250's summary says "the unexpected stop (0075, 20 µs) and the backstop keep their rules", but that clause is not in the committed text. The backstop needs none, because it moves no pin. The unexpected stop does need one.
  - Fix: except it by name: "except the unexpected stop (0075), which sets the pins within 20 µs without the wait". Spec should also say whether its pins keep the lines-before-PA10 order inside those 20 µs. That costs nothing in time and keeps item 4's order where it can.

## The RF-gone point, as openg7250 asked
- **Spec answers "after RF gone"** for every run-time return. For the unkey, the session end, the takeover, the standby, the fault entry and a key refused or released, that matches A3.9a: each starts with RF off, and the switch waits for RF gone.
- **For a reassert when pins are found out,** waiting for RF gone is right where RF may still be on: HIS 85 allows no switch back to receive while RF may be present. In practice the reassert comes when the firmware finds the path out while not transmitting. RF is then already off and gone, and the wait is short or nil.
- **The backstop** keeps its own rule of no pin moves, consistent with the same HIS concern.
- **The unexpected stop** is the one case that must act at once. That is F2.
