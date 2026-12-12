# HIS gate review 54: clean-room check (fw/v2-m4 DRDY grid, fw/v2-m3, fw/v2-m1, tb/v1.1, spec/draft)

- Date: 2026-12-12. Reviewer: openg7250-gate. Asked by openg7250.
- Base: his/next 7ca84726.
- Ranges asked:
  - fw/v2-m4 65186324..dc8b8d3c (the DRDY grid: 3e7b0c0d, d8b2f186, 4b50151f, 7c809173,
    dc8b8d3c);
  - fw/v2-m3 23df38ce..064e6de8;
  - fw/v2-m1 72013149..7be5e861;
  - tb/v1.1 76ab715a..d7792204;
  - spec/draft b00390ab..a2674239.
- Question: does anything add a hardware fact beyond his/next 7ca84726?
- Diffs and added-line extracts are in `.work/clean-room/r54/`. `gaps.py` lists the gaps
  and `mk.py` builds the diffs.

## Scope and gaps

Every range was reviewed from its last cleared head (review 52). Each such head is an
ancestor of the range's end.

| Branch | Cleared head | Asked start | What was checked |
|---|---|---|---|
| fw/v2-m1 | 029007a2 | 72013149, an ancestor of 029007a2, so no gap | 029007a2..7be5e861: 13 commits, 01b15d64 to 7be5e861 |
| fw/v2-m3 | 965c1b52 | 23df38ce | The gap holds only the merge 23df38ce, of fw/v2-m1 029007a2. Those m1 commits were cleared in review 52. The merge was checked with `--cc`; it also brought in the m1 commits ed8323f9, 72013149 and 029007a2. Own commit: 064e6de8 |
| fw/v2-m4 | 33470956 | 65186324 | The gap holds 65186324 (comments only, the fix for review 52's N1) and the merge 173db29a of 029007a2, checked with `--cc`. Then 3e7b0c0d, d8b2f186, 4b50151f, 7c809173 and dc8b8d3c |
| tb/v1.1 | 7d8d38cc | 76ab715a | The gap holds 685ea9ce, 721b282d, 7b82261b, dd9633fd, 7bde8b6b and 10d3669b. Diff 7d8d38cc..d7792204 |
| spec/draft | 976e69e1 | b00390ab | The gap holds 2e135fae and b00390ab. Diff 976e69e1..a2674239 |

## Findings by range

### fw/v2-m4: the DRDY grid

This range adds DrdyWatch, the grid of DRDY edges, with its period measure, warm-up and
regrid. It also adds the bus wait without the 8-byte loop alignment, and fixes the
D0–D7 comments.

**Hardware it relies on, all in HIS 80:**
- DRDY on PE10 and EXTI10, rising edge.
- DRDY at about 48 kHz, the same at every rate index (MEDIUM; the absolute rate is not
  measured).
- What a late read returns is not known (F4-Q6).

The code cites these correctly. It assumes nothing about what a late read returns: the
missed blocks and the block read late are counted as lost.

**The product's own choices, labelled as such:**
- DRDY_HZ 48 000 and DRDY_TOLERANCE_PCT 10. Both were already in the product before
  this range and are marked "assumed until it is measured".
- The block of 1024 services, the window of 64, the warm-up of 64 and the regrid after
  64 edges.
- The entry path, 2 µs, assumed until the first build with a key permit measures it.
- The latency spread, left at `None` and still to be measured.

**Emulator figures are kept apart from the hardware.** The emulator's one instruction a
cycle at 64 MHz, its DRDY period of 1333 instructions, and drdy_gap_max_us = 42 µs are
all named as the emulator's figures. 64 MHz is the product's own clock choice, HSI with
no HSE, already in main.rs. None of them is stated as a hardware fact.

**Disassembly is of the product's own image.** The bus-wait comment reads
`cortex_m::asm::delay`'s loop from the disassembly of fw-m4's own emulator images
(3e7b0c0d and be54bf20, addresses 0x08054DE8 and 0x08054DF0). It does not come from the
stock image.

**65186324 fixes review 52's N1.** The comment now separates the product's choice (one
write for the eight pins) from what HIS 80 says. It cites HIS 80 by d3da8b9e;
HIS 80's bus-cycle text is the same in 7ca84726.

No stock-firmware behaviour appears.

### fw/v2-m3

- 064e6de8 (calset): P-RF-2's t_settle against the build's P-RF-3 and P-TIM-2 values,
  with the 1.25 ms DUC packet period. These are spec rules on calibration-record values
  (B10.5, 0119). The test values are test fixtures.
- The merge brings only commits that were already cleared.

### fw/v2-m1

The m1 range is test rows from B2–B11: record, regport, session, discovery, DDC0 path,
store, the DUC length check and forbidden.rs' unasked-record callers.

- The register numbers in it are the product's own 7250 register map.
- The bytes are P2 packet bytes from the spec.
- `bias_words: Some([0, 0, 0])` is a test fixture for a complete calibration set. It is
  not a hardware value.

### tb/v1.1 and spec/draft

These cover the reference model's MAINTENANCE or IN_FAULT during a commanded reset
(A1.9, T-A1-49), the t_tx_locked skips, the Set IP burst on an emulator, the takeover
log bound, the retransmit notes, the editorial A1.12 item 1 and B3.5 discovery byte 23,
and the rebuilt catalogue.

The new `analysis/openhpsdr-offer-notes.md` also appears in tb's product/spec copy. It
compares G7250-P2 as the spec defines it with public host and Orion MkII sources. It
says nothing about the G7250 hardware and nothing about its stock firmware. The one HIS
item it mentions is HIS-17, as the condition for the microphone (0004).

## Verdict

**CLEARED.** Every range is cleared, with the gaps above included. No range adds a
hardware fact beyond his/next 7ca84726, and none carries stock-firmware behaviour. There
are no findings.

Watch items are unchanged. No range touches SEND, the transmit enable bits or the bias
settle.
