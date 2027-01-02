# HIS gate review 626: spec, the four accepted decisions, 17cb75cf..32e03e98 (local stack)

Range: 11 commits stacked in push order on spec/draft 17cb75cf, local,
reviewed read-only from a fetch of the product clone's spec/storm-guard.
The pieces:
- ..82d12792: 0155 (b), on c91e67b7;
- ..795953fa: 0156 (a), on d0181c90;
- ..e7df6629: 0157 (a), on 7eb2052d, 68b9c33e, 647b3fec;
- ..32e03e98: 0158 (1b) and (4a), on 74ae1263, 9371f78f.

ON8ST's word, 2 Jan 2027, was relayed by the openg7250 session.

Verdict: **CLEARED, no findings.** The whole stack clears, so each
intermediate head may be pushed in order; each one fast-forwards.

## Checks made here

- Range: ancestor ok, 0 merges, every author and committer on8st. The
  leak scan of the diff is clean; the message hits (bias, latch,
  register, CH394) are the spec's own terms. 0 stock words.
- **Acceptance commits:**
  - Each Status line reads accepted (ON8ST, 2027-01-02, with the option)
    and carries an Applied paragraph.
  - CHANGELOG has Decisions entries for 0155 to 0158, accepted.
  - No "(015x, proposed)" is left in network-interface.md.
  - The decision lists are updated (product handover, design note, 1.2
    version note, r1.0 PR checklist, release notes).
- **The text matches the option chosen:**
  - 0155 (b): B10.5b item 4. Every radio image refuses every CWX request
    fail-closed, with one admission check before any output moves. The
    emulator-only keying builds MAY pass CWX behind their identity check
    as emulator evidence only. Host CW as DUC I&Q under PTT is untouched.
    T-B10-59 is on the reference model. This is my 539 (b) with its
    conditions.
  - 0156 (a): the paragraph above Table A3-2, Table B8-2 `TRIP_COUNT`
    and register-map.yaml agree. One unreadable input is one trip; the
    SENSOR_IMPLAUSIBLE entry for the same reader is not counted again
    whichever unkeys first; unkeyed the fault counts alone, once. This is
    my "one" of 30 Dec. It closes the open TRIP_COUNT question (spec
    aedd50b6, held since then).
  - 0157 (a): P-TIM-2 at least 4800 samples, in the text and in Annex P
    Tables P-1 and P-4, as in review 619.
  - 0158 (1b) and (4a): A3.10 "Interrupt storms" and T-A3-86, as in
    review 623.
- **My notes are folded:**
  - 619 N1: the host note now says item 2 sets no floor on port 1029's
    unkeyed reads beside DDC0, so the lead holds only as far as those
    reads keep up.
  - 623 N1: T-A3-86 reads "no later than without the storm (earlier is
    the safe direction, as T-A3-13)" and records management answers and
    `hp_rx`.
  - 623 N2: sample-ready blocks lost while the line is masked are B11.7
    losses (byte 30 bit [0], the skip, `rx_lost`, `rx_late`).
- **The stack is consistent:** no duplicated test row id in
  network-interface.md at 32e03e98 (spec's row-aware redo of T-A3-84 to
  -86 holds). T-B10-58 and -59 are present once.
- **No hardware fact or stock basis** beyond what 619 and 623 cleared.
  0155 names HIS-12 for the CW path as open.

## Notes (no finding)

N1. CHANGELOG still carries "(draft, held" in three older entries at
32e03e98, the same three as at 17cb75cf: A3.9a items 2 and 4 (17cb75cf's,
which spec named), A3.5 "Entry" with code 19, and A3.10 (DL1) with code
19. They are older than this range. Clean all three with the next
editorial item, checking first that the other two were pushed.

N2. With 0156 accepted, fw-m4's TRIP_COUNT work held for ON8ST's word
(54339263) can come to review on its own line.

Cleared spec head after the push: 32e03e98 (17cb75cf..32e03e98 whole).
