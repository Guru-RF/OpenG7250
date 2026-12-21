# HIS gate review 226: spec/draft 44b4ae5d..d9f99571 (0147, stall while keyed)

Requested by openg7250 on 2026-12-21 as 84bd7e1c..d9f99571. The last cleared spec head is
44b4ae5d (review 222), so I reviewed from there. That takes in the two proposal commits of
0147, d1832331 and 84bd7e1c, which were not reviewed before. 2f746330 (0148, proposed) comes
after d9f99571 on origin/spec/draft and is not part of this review.

## Range checks
- 44b4ae5d is an ancestor of d9f99571. The range has three commits and no merges. Author and
  committer are on8st.
- Six files changed, 299 lines in and 11 out:
  - decisions/0147-a-backstop-when-the-radio-stalls-while-keyed.md (new);
  - spec/network-interface.md, spec/CHANGELOG.md, spec/register-map.yaml and
    spec/traceability-auto.md;
  - analysis/r1.0-pr-checklist.md.
- Saved for the record: .work/clean-room/r226/spec.diff and msgs.txt.

## Hardware statements

| Statement (spec A3.6 "Stall while keyed", 0147) | HIS basis | Check |
|---|---|---|
| PB14 low puts the drive (channel 1) and the bias (channels 2, 7, 8) at VrefL | HIS 85 SPI2 RESET and the channel map, VERIFIED; PB14 is already in Table A3-6b (0125) | right |
| Before PB14 is released, channels 1, 2, 7 and 8 are written 0 in HIS 85's order | HIS 85 "RESET and the 0 words" and the safe-state order | right; channel 1 written 0 as well is stricter |
| The step is called "the PA DAC at VrefL", never RF off; whether it ends RF, and whether a processor reset alone clears the FPGA's transmit enable, are an open radio check | HIS 85 bullet "RESET and RF out (KH1)" and the HIS 90 KH1 row (review 224) | right |
| No FPGA write, no SEND release, no T/R or chain A move by the backstop | HIS 80 (byte 0 bit 2, PROBABLE); HIS 85 "no switch back to receive while RF is present" | right, and matches my KH1 view |
| A3.9a item 1c's means rest on the same open check | HIS 85 KH1 bullet | right; item 1c's text is otherwise unchanged |

No new pin, register or chip fact enters. All the names are HIS 85, HIS 80 or names already
in the product spec. Decision 0147 states the tag of each fact it uses and keeps the
VERIFIED part apart from the radio facts.

## The four checks
- **Traceability:** each hardware statement traces to HIS 85 or HIS 80 as cleared (reviews 209
  and 224).
- **Tags:** HIS 80's PROBABLE is carried. Nothing is raised.
- **Indirect leaks:** none. There is no stock behaviour in the text, the decision or the commit
  messages.
- **Safety under 0023 and 0025:**
  - The backstop only acts while keyed. Its triggers are KEYED_TIMEOUT + 20 ms on the HP
    stamp and 20 ms without the limits' tick.
  - Its action is PB14 low, then a latched stop of PA DAC writes, then the A3.6
    unexpected-stop reset within 10 ms. It never keys, and it never moves a relay or
    releases SEND while RF may be present.
  - The start's fault (INTERNAL_ERROR 19, class 2, `keyed-stall`) and the fallback to an
    unexpected stop if the log entry is lost both err to the safe side.
  - T-A3-82 tests it, with no stall (c) and a stall while unkeyed (d) as controls.

## Scans
- **Token scan of the added lines:** PB14 (34), DAC (20), bias (18), latch (5), HIS 85, HIS 90,
  HIS 80, HIS-13 and register. All are cleared HIS 85 and HIS 80 names, or spec names.
- **Commit-message scan:** the same names.

## Notes (not findings)
- **N1 (wording):** A3.6, A3.9a item 1c and 0147 say the HIS 90 radio-check row is "to come" or
  "coming", and 0147 cites the VrefL fact as "relayed by the openg7250 session". The row has
  been in his/next since 458f9882 (review 224, pushed), and the fact is HIS 85's own. A later
  editorial pass can cite "[HIS] HIS 85, SPI2 'RESET and RF out (KH1)'" and "[HIS] HIS 90, the
  KH1 row".
- **N2 (for fw-m4's backstop review):** the spec rightly says the safety executor uses no lock
  the network tasks hold. So PB14 goes low without waiting for an SPI2 lock, unlike "PB14 low
  under the SPI2 lock" in the coordinator's summary.
  - A network task stalled inside a PA DAC write can resume after PB14 low and raise LD.
    HIS 85 says it is not known whether a word latched while RESET is low reaches its output.
  - So the review will need the DAC write path to check the backstop's mark right before LD,
    with no gap a preemption can fall into (for example, the check and the LD high in one
    critical section). T-A3-82 (b) then confirms it.

## Verdict
CLEARED, no findings. The cleared spec head is now d9f99571. N1 is editorial. N2 goes to
fw-m4's backstop review.
