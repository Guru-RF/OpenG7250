# HIS gate review 285: spec/draft 1fcfdb06..b8e73ab9

Requested by openg7250 on 2026-12-25. Three editorial commits, pushed, product side (the
spec), after the count on fw/v2-m1 dedd9601:
- 4c42f38d: T-B11-17 and T-B11-18 after 0149 (a1);
- 5f6a12f4: the B10.7 "DUC I&Q bursts" firmware note, unkeyed beside DDC0;
- b8e73ab9: T-A3-76's order brought into line with A3.9a.

## Range checks
- 1fcfdb06 (the cleared spec head, review 284 extended) is an ancestor of b8e73ab9. The range
  has three commits and no merges. origin/spec/draft is b8e73ab9. Author and committer are
  on8st on all three.
- 3 files changed, 23 lines in and 5 out: `CHANGELOG.md` (three editorial lines),
  `network-interface.md` (the B10.7 note, rows T-A3-76, T-B11-17 and T-B11-18) and
  `traceability-auto.md` (0149's row now also lists B11, from the two T-B11 rows that cite it).
- Saved for the record: .work/clean-room/r285/diff.txt, msgs.txt, and the base text
  ni-base.md (network-interface.md at 1fcfdb06).

## Clean room
- No new HIS fact. Every statement the diff adds restates, or points to, text that was
  already in the spec at 1fcfdb06:
  - "the 64 MHz core" and "48 and 96 run without loss, 192 loses with each loss marked" are
    0149 (a1), already in the base text in B6.7, D36 and T-B6-09;
  - "unkeyed, DDC0 has the bus first, port 1029 read as the budget allows, the drops only in
    `gap_1029`" is B10.7 "DDC0 beside a DUC stream" item 2, and the unread port 1029 while TX
    is not armed is item 3, both already in the base text;
  - T-A3-76's order (RF off, RF gone after `t_rf_off`, SEND released, the relays, `t_settle`,
    SEND) is A3.9a item 4's unkey and key sequence, with items 1 and 2 for RF gone and the
    settle. The old row put SEND's release before `t_rf_off`, against A3.9a. The relays it
    now lists (T/R relay, RX attenuator during TX, the deferred band relays) are item 4's and
    A3.1b's;
  - "no relay write while SEND is asserted" now follows from that order and from A3.1b (no
    RF-path change applied while keyed). It is a consequence of existing rules, not a new
    requirement.
- No stock behaviour is described. The diff and the messages have no "stock", V1.0.1,
  V2.0.1 or "factory".
- **Token scan:**
  - "64 MHz core" in the CHANGELOG line, and "CH394Q" in T-B11-18. Both were already in the
    base text: the core clock is the project's own decision 0149, and the CH394Q line of
    T-B11-18 is unchanged.
  - Nothing else.
- **Commit-message scan:** "MHz" (the same "64 MHz core", 0149). Nothing else.
- **Safety under 0023 and 0025:**
  - T-A3-76 is now stricter. It checks that RF is gone before SEND is released, which is the
    order A3.9a always required.
  - The T-B11 rows keep their checks at 96 ksps, a rate without loss. At 192 and 384 they
    judge by T-B6-09's marks, so an unmarked loss still fails.
  - The B10.7 note narrows only the firmware note's own scope to what item 2 already allowed.
    The keyed bound of port 1029 is unchanged.

## Findings
None.

## Notes
- N1: T-B11-17's rate changes to or from 192 ksps rest on T-B6-09's marks, and so on the
  18 % share that T-B6-09 sets for the emulator builds from eec20e76 on. That holds only on
  the emulator. On the radio the bound waits for the FPGA bus timing (HIS 90 F4-Q1), as
  T-B6-09 already says. No new item.

## Verdict
CLEARED, no findings. Cleared spec head b8e73ab9.
