# HIS gate review 307: tb/v1.1 82797dde..519e7d01

Requested by openg7250 on 2026-12-25. Eight pushed commits on the product side (the bench):
- three refmodel commits for spec 8686ac46's SEND: 5820202d, 51a9befa and 519e7d01;
- four test rows moved to PC7, PF6 and PH11: 9159eab6 (T-A3-80), 9fe0a8ef (T-A3-81), a74239d4
  (T-B10-13) and a91979bc (T-A3-73);
- e55cee8a, which answers 300 N1.

## Range checks
- 82797dde, the cleared tb head, is an ancestor of 519e7d01. origin/tb/v1.1 is 519e7d01.
- There are eight commits and no merges. Author and committer are on8st on all of them.
- 11 files changed, 237 lines in and 101 out. product/spec is untouched.
- Saved for the record: .work/clean-room/r307/diff.txt and msgs.txt.

## Clean-room scan
- The hits are cleared HIS 85 names: PC7, PF6, PH11, PF4, PB14, PA11, SPI1, the bias channels 2,
  7 and 8, and chain A bit 7. They are also used in the hw.trace event fields.
- The lines are judged against their RX levels (`TR_RX`, VERIFIED). The unit fixtures use
  "1 - RX" as TX only.
- "The 7 MHz state" is a band, not a radio value.
- There are no hits for "stock", "V1.0.1", "V2.0.1" or "factory".

## Content
- **The refmodel.** At the unkey, SEND is released in one write. The return to receive (T/R,
  the band relays, the deferred attenuators) comes in a later write, WRITE_GAP_US = 10 µs after,
  in the same tick. A key released before RF releases SEND first too. A key waiting through the
  unkey commands its band relays in that later write.

  This is A3.9a after spec 8686ac46: "in a later write, not the same one". The 10 µs gap is the
  model's own choice, not a radio value.

  openg7250 reports the model checked on rgate36 against rgate30: the 43 rf.log rows in three
  variants are unchanged, except T-A3-13 going from skip to pass, which is outside this range. I
  did not rerun cargo.
- **300 N1 (e55cee8a).** `send_line_changes` is now 1 when any of the three lines leaves RX, and
  0 when all three are back. A unit covers a partial key. **300 N1 is closed.**
- **T-A3-80.** SEND's release is the three lines back at RX. Then chain A bit 7 must clear in a
  strictly later frame (`bit7 > send`), and every T/R line must be at RX. A bit 7 cleared before
  the lines fails.
- **T-A3-81, T-B10-13 and T-A3-73.** SEND now comes from the three lines. T-B10-13 drops the
  latched-frame SEND bit. Without hw.trace, each of these is a part.
- **Known.** T-A3-75, -76, -80 and -81 fail on the emulator on dedd9601's order until 8076a607.
  That is the bench now matching the spec.

## Finding
**F1 (traceability, tag; the same point as 297 F1).** About ten new comments and docstrings call
chain A bit 7 a relay, several of them citing spec 8686ac46:
- trace.py line 367, `SEND_BIT`: "a T/R bit and one of the relays";
- trace.py line 429;
- t_a3_81.py line 57;
- t_b10_more.py line 1678;
- t_emu_a3.py line 741;
- unit test_a3_80.py line 65: "Spec 8686ac46: chain A's bit 7 is a relay";
- test_a3_81.py line 169;
- test_emu_a3_whole.py line 236;
- test_skips_f7a8.py line 105.

Spec 8686ac46, after 297 F1, says "chain A's T/R bit 7 (a T/R relay or PA-enable line, [HIS]
HIS 85), which A3.9a orders with the relays". [HIS] HIS 85 has it as "a T/R relay or PA-enable
line" (HIGH as the alternative). So these comments state a hardware fact more firmly than the
HIS does, and they credit it to the spec.

- **Fix:** use spec's wording, for example "chain A's T/R bit 7 (a T/R relay or PA-enable line,
  HIS 85), ordered with the relays (A3.9a), not SEND".
- **What stays:** the code and the judging are right as they are. Bit 7 is ordered with the
  relays and is not read as SEND. The fix is to text only.
- **Already known:** openg7250's request names the SEND_BIT comment, and says the t_m3_rfpath
  probe label "chain A bit 7" for SEND stays until P-SYS-8. That label is a different matter and
  can stay. It is the "one of the relays" or "is a relay" wording that must change.

## Verdict
FINDINGS: F1, no clean-room leak. 300 N1 is closed. The cleared tb head stays 82797dde until F1
is fixed. The refmodel and row changes are otherwise cleared.
