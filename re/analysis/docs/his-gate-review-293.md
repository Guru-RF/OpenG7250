# HIS gate review 293: spec/draft 617728e1..486d7a36

Requested by openg7250 on 2026-12-25. One commit, pushed, product side (the spec):
- decision 0152, proposed and not accepted: the keyed DUC stream at 192 ksps on the 64 MHz core;
- review 291's N1: the "DDC0 giving way for the bus" example is dropped from T-B6-09.

## Range checks
- 617728e1 (the cleared spec head, review 291) is an ancestor of 486d7a36. The range has one
  commit and no merges. origin/spec/draft is 486d7a36. Author and committer are on8st.
- 5 files changed, 168 lines in and 2 out: the new 0152, a checklist line, the CHANGELOG, row
  T-B6-09, and traceability-auto ("proposed, not applied").
- Saved for the record: .work/clean-room/r293/diff.txt and msgs.txt.

## 0152 against the spec
- **"What the spec already decides" matches the base text.**
  - `ddc0_keyed_max` is 0 until a run shows 48 (B4.8, B10.7 item 1, 0142).
  - Port 1029's 2 ms bound is a keyed MUST with no margin figure (0141, B10.7 "DUC I&Q bursts").
  - A3.10: load may cost the owner's packets, never the tick or an unkey.
  - The decision changes none of these. Until accepted, the spec stands.
- **The figures are fw-m4's emulator reading on dedd9601.** They are named as a first reading,
  and 0152 says that on the radio they are a floor (0149).
  - The arithmetic holds. 1452 bytes at 16 MHz is 726 µs, and 800 datagrams a second (one each
    1.25 ms at 192 ksps) is about 581 ms of bus time.
  - 4 KiB holds two datagrams, 2.5 ms at 192 ksps.
  - DDC0 at 48 takes about 17 % of the bus, as in B10.7.
- **The options are traceable.**
  - (b) is 0006's option 5B, which 0006 kept as the fallback "if 1 ms is too costly", to be
    listed as a deviation.
  - (c) is 0149 (b).
  - "More buffer is not an option" is 0053 and 0141 (b).
  - The sub-choice (i) is what 0142 already allows.
  - No option cuts the safety tick's timing (A3.10). (a) cuts its work per call only.

## Against review 291 N1
Closed. T-B6-09's send-side example is now only "a packet dropped at a full transmit buffer"
(T-B11-05, T-B11-18). The CHANGELOG line records the drop.

## Clean room
- No new HIS fact. The hardware terms named are already in cleared spec text, in 0149 and its
  sources: SPI6 at 16 MHz, PLL1 from the HSI, RM0468, DS13311, `CORE_HZ`, the CH394's SPI clock
  of about 17 MHz from [HIS] HIS 40, and P-NET-1.
- The measurement names (`pass_us_ps`, `duc_iq`, `status_keyed`, `ducproc`) are the firmware's
  own.
- No stock behaviour is described. "Stock" appears only in an unchanged checklist line (the
  return to stock, 0114).
- **Token scan:** MHz (the 64 MHz core, SPI6 at 16 MHz, the CH394's 17 MHz), PLL1, HSI and the
  DMA question. All are already in the cleared 0149 or B10.7.
- **Commit-message scan:** MHz, the same.
- **Safety under 0023 and 0025:** unchanged. The decision is a proposal, and its recommendation
  keeps 1 ms status and the tick.

## Findings
None.

## Notes
- N1: 0006 ties option 5B to HIS-14 and HIS-18 showing that 1 ms status is not affordable
  (0006, lines 234 and 345). 0152 would take it on an emulator count, which 0152 itself calls a
  floor for the radio. If ON8ST picks (b1) or (b2), the accepted text should say that its basis
  is the bench reading, and whether HIS-14 and HIS-18 still get a radio check. Then 0006's
  condition is answered, not passed over. This is for spec at acceptance, and it is not a
  condition of this review.

## Verdict
CLEARED, no findings. Review 291 N1 is closed. The cleared spec head is 486d7a36.
