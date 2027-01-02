# 0158 — Interrupt storms: every outside source counted and shed, a thread-mode floor

- Status: accepted (ON8ST, 2027-01-02, (1b) and (4a), relayed by the openg7250 session). Proposed 2027-01-02, from fw-m4's coming storm guard (the vector that serves the CH394's
  INT# took the whole core for 1.8 s in T-A3-13), relayed by the openg7250 session with a go for a
  held draft. Draft by this session. Recommendation: (1b) and (4a); item (2) is an open question.
  It adds a MUST to A3.10, so it needs ON8ST's word, put to ON8ST by the openg7250 session.
- Date: 2027-01-02
- Builds on: 0022 §16 (safety timing independent of load), 0147 (A3.6 "Stall while keyed", the
  backstop), 0149 (the sample-ready budget, DL1), 0154 (masked sections; the independent watchdog
  as the last resort); A3.10's informative whole-entry count and "storm-at-floor run" (the gate's
  choice (a), review 535; review 544 F1: no per-ms floor stated).
- Questions for ON8ST: (1) must every interrupt source from outside the core be counted and shed
  past the cap, and is the thread-mode floor a figure (1a) or a rule on the outcomes (1b)? (4)
  unkeyed, does the same rule hold (4a), or is the independent watchdog the accepted bound (4b)?


Applied (2027-01-02, at acceptance): A3.10 "Interrupt storms", T-A3-86, T-A3-13; `spec/CHANGELOG.md` "Decisions:"; the decision lists (`product-handover.md`, `design-note.md`, the 1.2 version note, `analysis/r1.0-pr-checklist.md` section 1, the release notes section 2); the header's Status line.
## Context

A3.10 says the watchdog, the keyed timeout, limit actions and arm drops MUST meet their timing
"under any received packet load the link can carry", and that load "MUST NOT delay an unkey". For
one interrupt source only, the radio's own sample-ready service, it says how: past 500 µs of each
1 ms slice that service sheds its edges. Beside that, informative only, the firmware keeps a second
count "of the interrupt's whole time from entry to leaving, shed entries included, carried across
slices, against a cap that only a storm of edges reaches; so in a storm thread mode, where the
safety tick and the independent watchdog's refresh run, keeps a share of each millisecond". The
share is "a firmware figure, not a spec figure, judged by the storm-at-floor run"; the cap is 750 µs
a ms on fw/v2-m4 040ac513. No T-row defines that run.

fw-m4 found that the vector that serves the CH394's INT# (PC13, [HIS] HIS 40; on fw-m4's design
EXTI15_10, which serves lines 10 to 15 together) took the whole core for 1.8 s under T-A3-13's
flood, relayed by the openg7250 session on 2027-01-02. That fails A3.10's MUST and T-A3-13, so the
outcome is covered. What is not covered:

- The mechanism. The count and the shed name only the sample-ready service, and the count is
  informative even there. Nothing bounds another interrupt entry, asks it to shed, or names a
  vector that several sources share.
- A floor. The thread-mode share has no figure and no rule, and no row judges it.
- A storm that packets do not cause (an INT# that chatters or stays asserted). It is not "load" in
  A3.10's sense. Keyed, A3.6 bounds it: the backstop runs "at a priority above every task and
  every interrupt of that handling, the sample-ready (DRDY) service included", and acts when the
  safety tick "has not run for 20 ms". Unkeyed, only the independent watchdog bounds it (a reset,
  at most 2.177 s, A3.10), and the spec does not say so.

## Options

### Item 1: the count, the shed and the floor

In both options the count becomes normative and covers every interrupt source from outside the
core: the sample-ready line, the CH394's INT#, and every other source the firmware serves on a
vector that either shares. Past the cap in a slice, the firmware MUST shed the source whose entries
pass it: it stops taking that source's interrupts (it masks the line) and serves the source later
from thread mode or a bounded poll, then takes its interrupts again. The cap stays a firmware value.
The options differ in how the floor is stated.

#### (1a) A spec figure

Thread mode keeps at least 250 µs of each 1 ms slice under a storm on any such source, measured
from entry to leaving of every such interrupt (1000 µs less fw/v2-m4 040ac513's 750 µs cap).
- For: one number that a run measures directly, and that a firmware review can check against the
  cap. Against: it fixes a share that only the safety timing needs, and it binds every later
  design to today's cap. Measuring the share needs a trace of every entry and exit.

#### (1b) A rule on the outcomes (recommended)

Under a storm on any such source, the safety tick, the keyed timeout, limit actions, arm drops,
the session watchdog (B5.6) and the refresh of the independent watchdog each keep their timing, as
without the storm. While keyed, the backstop of A3.6 never acts. The share is recorded by the run
as information.
- For: it judges what the share is for, and it leaves the split to the firmware, as A3.10 does for
  the budget. Against: there is no single number to check at review; the run is the only judge.

### Item 4: unkeyed

#### (4a) The same rule, keyed or not (recommended)

The count, the shed and the floor of item 1 hold in every state.
- For: the shed runs in the firmware whatever the key state, so it costs nothing more. Arm drops
  and the session watchdog keep their timing unkeyed as A3.10 already asks. Against: none known.

#### (4b) The independent watchdog as the last resort

Unkeyed, a storm that packets do not cause is bounded by the independent watchdog's reset (at most
2.177 s), as 0154 accepts for a hang in a masked section.
- For: no new rule unkeyed. Against: the radio resets under a chattering INT# line, and an arm
  drop may come up to 2.177 s late.

## Item 2: line 13 once shed (question, not decided)

What the spec can say without the [CH394] datasheet:

- Packets lost while a source is shed are load in A3.10's safe direction. They are counted as
  today: `hp_rx`, `gap_1027`, `gap_1029` (B2.3, B11.6).
- Before it takes the CH394's interrupts again after a shed, the firmware checks each open socket's
  received size. B2.3 already counts such a check as a packet's arrival. So a packet already held
  in a socket does not wait for an edge that was shed.
- With INT# held asserted, an edge-triggered line gives no further edges. The sockets are then
  served only by that check or by a poll.

Open question for the [CH394] datasheet: does the CH394 keep each socket's interrupt state set
until the firmware clears it, so that a shed INT# delays packets but loses none? Until that is
answered, the spec does not say that a shed loses nothing.

## Recommendation

(1b) and (4a). The rule judges the safety timing that the share exists for. It holds in every
state, and the run of item 3 is its judge.

## Decision ((1b) and (4a); accepted)

1. A3.10: every interrupt entry from a source outside the core (the sample-ready line, the
   CH394's INT#, and every other source served on a vector that either shares) counts in the
   whole-entry count, shed entries included, carried across slices against a cap. Past the cap the
   firmware sheds the source: it masks its line and serves it later from thread mode or a bounded
   poll, then takes its interrupts again. The cap is a firmware value.
2. Under a storm on any such source, the safety tick, the keyed timeout, limit actions, arm drops,
   the session watchdog and the refresh of the independent watchdog keep their timing. While
   keyed, the backstop of A3.6 never acts. This holds keyed and unkeyed.
3. Before it takes the CH394's interrupts again after a shed, the firmware checks each open
   socket's received size. Whether a shed INT# loses nothing is open (item 2).
4. T-A3-86 defines the storm-at-floor run. T-A3-13 points to it.

## Cost

- Spec: A3.10, one paragraph "Interrupt storms"; T-A3-86 new (one test id more); T-A3-13 one pointer.
- Firmware: fw-m4's storm guard, the count and shed on every outside source, and the
  received-size check after a shed. Emulator: an edge-storm fixture on INT# and on the
  sample-ready line.
- Tests: T-A3-86.

## Consequences

- Spec: A3.10; T-A3-13, T-A3-86.
- Decisions: 0149's budget and 0154's masked rule are unchanged. A3.10's informative count
  becomes normative under item 1.

## Sources

- Spec A3.6 "Stall while keyed", A3.10, B2.3 "When a DUC stream runs" item 1 (a check of the
  socket's received size), B5.6, B11.6; T-A3-13; decisions 0022 §16, 0147, 0149, 0154; [HIS]
  HIS 40 (INT on PC13); fw-m4's finding (the 1.8 s under T-A3-13, the EXTI15_10 vector), relayed
  by the openg7250 session on 2027-01-02; gate reviews 535 and 544 F1.
