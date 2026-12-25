# HIS gate review 297: spec/draft 46a2cabe..77b16ffd

Requested by openg7250 on 2026-12-25. One pushed commit on the product side (the spec),
77b16ffd. It names SEND for A3.9a and T-A3-76 until P-SYS-8. Spec asked the gate two HIS
questions with it.

## Range checks
- 46a2cabe, the cleared spec head, is an ancestor of 77b16ffd. origin/spec/draft is 77b16ffd.
- There is one commit and no merges. Author and committer are on8st.
- 2 files changed, 16 lines in and 2 out: network-interface.md (A3.6 after Table A3-6b, and
  T-A3-76's row) and CHANGELOG.md.
- Saved for the record: .work/clean-room/r297/diff.txt and msgs.txt.

## Clean-room scan
- The diff and message scans hit only the cleared HIS 85 names (PC7, PF6, PH11, chain A,
  bit 7) and the open-question id HIS-09.
- There are no hits for "stock", "V1.0.1", "V2.0.1" or "factory".
- No stock sequence or timing is added.

## The two HIS answers (from his/next d59fc16f, his/85-rf-control.md)
1. **Which line is SEND, and what PF4 does: nothing in HIS 85 is firmer than HYPOTHESIS.**
   - "One of PC7, PF6 and PH11 is likely the rear SEND output; which one is open
     (HYPOTHESIS)." The radio check is the rear SEND contact against each line, keyed into a
     dummy load. This is the same as question 1 of the transmit HIS questions and the
     radio-day checklist row.
   - "The function of each line is HYPOTHESIS", for all four T/R lines, PF4 included. HIS 85
     gives PF4 no function beyond that. It is not a SEND candidate.
   - The function of each T/R line stays open in HIS 85's "Open" list, under HIS-20.
   - The levels are tagged separately:
     - the RX levels are VERIFIED: PF4 high; PF6, PC7 and PH11 low;
     - the transmit levels are PROBABLE: PF4 low; PF6, PC7 and PH11 high. These are levels
       the stock firmware drives, with no other basis.
2. **Chain A bit 7: the HIS does not name it the T/R relay drive.**
   - In the SPI1 section: "bit 7 is a T/R relay or PA-enable line" (HIGH). The HIGH covers
     that it is one of those two, not which one.
   - Under "Keying": "Bit 7 (the T/R bit) set in transmit, clear in receive" (PROBABLE).
   - Both say that bit 7 MUST be clear in every frame while not transmitting.
   - Table A3-6b's label "T/R bit 7" agrees with "T/R bit", but neither says relay.

## Finding
**F1 (traceability, tag).** The new A3.6 sentence says "not chain A's T/R bit 7, which is one of
the relays". The CHANGELOG entry says the same ("one of the relays"). [HIS] HIS 85 has bit 7 as
"a T/R relay or PA-enable line" (HIGH as the alternative), so calling it a relay is firmer than
the HIS.
- **Fix:** name it as the HIS does. For example: "not chain A's T/R bit 7 (a T/R relay or
  PA-enable line, [HIS] HIS 85), which A3.9a orders with the relays".
- The rule itself can stay as written. Bit 7 then moves only after all three candidate lines
  are back at RX, in a later write. That is safe either way: RF is already off and t_rf_off
  has passed by then, which keeps HIS 85's "no switch back to receive while RF is present:
  the drive goes first". Bit 7 still ends clear once the unkey is done.
- The change is to the tag and wording only. T-A3-76's row needs no change for it, because it
  says "the relays in a later write" and lists "T/R relay" as before.

## Notes
- **N1 (tb).** The new text says a relay written in the same write as SEND's release does not
  count as after it. tb's T-A3-76 judge (tb 8a930a96, cleared in 295 B) accepts a relay move
  with the same t_us as the release as one latch with it. Under 77b16ffd that is a fail, so tb
  needs to drop the same-latch allowance and require the relay word in a later event.
- **N2 (spec consistency).** 0066 item 8 and the Annex P index row for P-SYS-8 say that SEND,
  while P-SYS-8 is pending, has no pin, is not driven and is not offered. The new text takes
  each of PC7, PF6 and PH11, which the firmware already drives as T/R lines, as SEND for the
  ordering. These do not conflict: no pin is driven as SEND, and the three lines are driven as
  T/R lines in any case. A clause in A3.6 saying so would stop a reader seeing a contradiction
  with 0066 item 8.

## Verdict
FINDINGS: F1, no clean-room leak. The cleared spec head stays 46a2cabe until F1 is fixed. N1
goes to tb and N2 to spec.
