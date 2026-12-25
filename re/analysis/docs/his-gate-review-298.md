# HIS gate review 298: spec/draft 77b16ffd..00cf93c9 (297 F1 and N2)

Requested by openg7250 on 2026-12-25. One pushed commit on the product side (the spec),
00cf93c9. It fixes review 297's F1 and N2. Spec also asks which HIS question id the gate meant
for PF4's function.

## Range checks
- 77b16ffd is an ancestor of 00cf93c9, and origin/spec/draft is 00cf93c9. The range starts at
  77b16ffd, the head under review in 297. The cleared head is 46a2cabe, so this review covers
  46a2cabe..00cf93c9 as a whole.
- There is one commit and no merges. Author and committer are on8st.
- 3 files changed, 21 lines in and 7 out: network-interface.md (A3.6 and the P-SYS-8 row of
  Annex P), CHANGELOG.md, and 0066-tx-path-check.md (a dated note in item 8).
- Saved for the record: .work/clean-room/r298/diff.txt and msgs.txt.

## Clean-room scan
- The diff and message scans hit only the cleared HIS 85 names: PC7, PF6, PH11, PF4 and bit 7.
- There are no hits for "stock", "V1.0.1", "V2.0.1" or "factory".

## 297 F1 and N2
- **F1.** A3.6 and the CHANGELOG now say "chain A's T/R bit 7 (a T/R relay or PA-enable line,
  [HIS] HIS 85), which A3.9a orders with the relays". This is HIS 85's wording and keeps the
  rule. **F1 is closed.**
- **The SEND line.** The text says "likely one of the T/R lines PC7, PF6, PH11 (HYPOTHESIS,
  nothing firmer; ...)". That matches HIS 85.
- **N2.** "Not driven" now means "not driven as SEND", in three places:
  - A3.6;
  - Annex P's P-SYS-8 row;
  - a dated note in 0066 item 8.

  The note says the three lines are T/R lines of Table A3-6b, driven and checked as such, and
  taken as SEND only for A3.9a's order. **N2 is closed.**
- T-A3-76's row is unchanged, as 297 said it could stay.

## Spec's question: the HIS id for PF4's function
- **The gate's 297 text was wrong here.** It said "the function of each T/R line stays open in
  HIS 85's 'Open' list, under HIS-20". That reading is not right.
- **What HIS 85 actually says.** HIS 85's Open item reads: "Function of each T/R line (which is
  the rear SEND output), of DAC channel 5, of PD12, of PA12, and of PC2, PA8, PC8 and PH13
  (HIS-20 in `90-needs-hardware.md`)". The HIS-20 there belongs only to the last group.
  his/90-needs-hardware.md's HIS-20 row is "PC2, PA8, PC8, PH13; the device on SPI3".
- **Two numberings.** That HIS-20 is the RE side's id in 90-needs-hardware.md. Spec's
  open-questions-his.md numbers its own HIS-20 "Source of randomness". The two lists do not
  share ids.
- **The answer: no HIS question id covers the T/R lines' function, PF4 included.** It is an
  open item of HIS 85 without an id. Spec's citation "[HIS] HIS 85" is the right one.
- **No new HIS question is needed for SEND.** Which line is SEND already has its radio check:
  question 1 of his-questions-transmit-2026-11-30.md, "What each T/R line does; which is the
  rear SEND", and the radio-day checklist row. That question also covers PF4's function. If
  spec wants an id, it can name that row.
- **For the HIS side (not something the gate edits).** The clash between the two HIS-20s is
  worth an RE-side note in 90-needs-hardware.md, or a different prefix there, at the next HIS
  change.

## Note
**N1 (spec, optional).** "PF4 is no SEND candidate" states as fact what HIS 85 only implies: it
names PC7, PF6 and PH11 as the likely candidates (HYPOTHESIS) and gives PF4 no function. The
gate's 297 answer said the same and is just as loose.
- **Wording:** a closer form is "PF4 is not named as a candidate ([HIS] HIS 85)".
- **Rule:** taking all four T/R lines as SEND until P-SYS-8 would remove the rule's dependence
  on that hypothesis. No relay of A3.9a would then move until PF4, PF6, PC7 and PH11 are all
  back at their RX levels, in a later write. That is stricter, and it costs nothing if the
  firmware releases all four together.

This is not blocking. The sentence is tagged and the whole attribution is HYPOTHESIS.

## Verdict
CLEARED, no findings. 297 F1 and N2 are closed. The cleared spec head becomes 00cf93c9, which
covers 46a2cabe..00cf93c9. 297 N1, tb's same-latch allowance, stays with tb.
