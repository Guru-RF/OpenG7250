# HIS gate review 295 (part A): spec/draft 486d7a36..db509927

Requested by openg7250 on 2026-12-25. This is part A. Part B, tb's units, follows as its own
review request. The range is three pushed commits on the product side (the spec):
- 8c0e0f91 adds fw-m4's split of the keyed second between bus and core to 0152's Context, and
  notes 293 N1 for the case that (b) is chosen.
- 25745a9d records that ON8ST accepted 0152 on 2026-12-25: (a) firmware cost work, (b) as the
  named fallback below 10 % margin, and (i) r1.0 ships with `ddc0_keyed_max` 0.
- db509927 makes two editorial changes: T-B6-09's rx_lost window, and the start of B10.7
  item 1's keyed interval.

## Range checks
- 486d7a36, the cleared spec head, is an ancestor of db509927. origin/spec/draft is db509927.
- There are three commits and no merges. Author and committer are on8st on all three.
- 6 files changed, 124 lines in and 33 out:
  - the 0152 decision file;
  - network-interface.md;
  - CHANGELOG.md;
  - traceability-auto.md;
  - the r1.0 PR checklist;
  - the release-notes draft.
- Saved for the record: .work/clean-room/r295/diff.txt and msgs.txt.

## Clean-room scan
- **The diff scan.** It hits MHz figures, HIS-14 and HIS-18, and "SPI6, BDMA into SRAM4".
  - SPI6, BDMA and SRAM4 describe the firmware's own transfer design (net.rs `CsDevice`), named
    in MCU terms.
  - 64, 128 and 16 MHz are the image's own clocks.
  - "About 17 MHz" is P-NET-1's existing bound. It is cleared HIS 40 (MEDIUM), and the spec
    already cited it before this range.
- **"stock".** Both hits are unchanged context lines: "return to stock" in the checklist, and
  the release notes' opening line.
- **The commit messages.** The scan hits only MHz figures and HIS-14 and HIS-18. There are no
  hits for "stock", "V1.0.1", "V2.0.1" or "factory".
- **What the figures rest on.** The new numbers come from the emulator's count of our own image
  (dedd9601 and 6185106c) and are marked as a floor for the radio, not as a radio measurement.
  They are:
  - 722 µs of wire time per datagram, 800 datagrams a second;
  - about 50 ms for the status packets and about 360 ms for the core;
  - 630 ms bound to the bus;
  - the 18 % that 128 MHz would free, marked as fw-m4's estimate.

  None rests on stock behaviour.

## Content
- **The Context table.** The parts add up: 578 + 50 + 360 ms is about 990 of the 992 ms busy.
  800 datagrams a second matches 192 ksps at 240 samples a datagram. The "about 91 %" figure
  (three summed rows) and the 992 ms pass time are both in the earlier table, so the release
  notes' "about 91 %" is consistent with it.
- **The Decision.**
  - (a) changes no requirement. 1 ms keyed status (B9.4, 0006) and port 1029's 2 ms bound
    (0141) stay, and so does the tick's work (A3.10).
  - (b1) and (b2) are not chosen now. Either would need a new word from ON8ST, and that word
    must name its basis, the emulator count as a floor for the radio, and say whether HIS-14 and
    HIS-18 still get a radio check. That is what 293 N1 asked for. **293 N1 is closed.**
  - (i) follows from the existing `ddc0_keyed_max` rule (B4.8, Annex P). T-B10-55's second half
    and T-B10-58 are marked open, and their text is unchanged.
  - (c) stays with 0149 (b), after r1.0.
- **B10.7.** The two new sentences are informative:
  - item 1 says r1.0 ships with 0 unless the run has passed;
  - the "DUC I&Q bursts" note says the bound is met by costs, not by slower status.

  The bus-time sentence names no SPI figure, only "the SPI clock known to work". It is marked
  as an emulator count.
- **db509927.**
  - B10.7 item 1's keyed interval now starts at the first step of the key sequence (A3.9a
    item 4: the bias and chain A leave their safe levels, per 0088), as item 2's already does.
    So the packets not sent during the settle belong to the planned reason-15 skip, and T-B10-55
    says so.
  - T-B6-09's rx_lost check now requires a rise of exactly the skipped packets, over a window
    between two of the radio's own `GET_STATS` answers, with one packet period of tolerance at
    each edge. This is a bench rule only.
- **Traceability.** 0152's row becomes 3 and 1, traced to B10, and loses its "proposed" note.
- **The checklist and release notes.** Both list 0151 and 0152 with their dates, and state that
  neither changes a requirement.

## Verdict
CLEARED, no findings. 293 N1 is closed. The cleared spec head becomes db509927.
