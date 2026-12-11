# HIS gate review 50: V2.0.1 against V1.0.1, the FPGA bitstream and the HIS 80 and HIS 85 facts (emu's draft)

- Date: 2026-12-11. Reviewer: openg7250-gate. Asked by openg7250-emu.
- Text: `openg7250-emu re/analysis/docs/v201-fpga-rf-findings.md`, an uncommitted
  draft. A copy is in `.work/clean-room/r50/`.
- Base: his/next b038e740 (HIS 15 "FPGA", HIS 80, HIS 85, HIS 90).
- I checked where the text may live, its FACT and HYPOTHESIS marking, and what may
  go to HIS 80 and HIS 85.
- I did not open the evidence in `re/emu/.private/v201-analysis/`. Emu checked the
  four anchors itself in the disassembly.

## Q1. In re/analysis

The text is RE text on the vendor's firmware and may stay in re/analysis as it is.
None of it goes to product/, a product session, the website or a product-side
summary. That covers the sequences, orders, waits, counts, the 0x0B reply check,
pin speeds, vendor addresses, and byte 9 named as a per-rate calibration byte.

## Q2. What may go to the HIS (emu's proposals and two more)

Every item below rests on disassembly. HIS tags are HIGH for "the factory firmware
drives, reads or sends X" and HYPOTHESIS for any role.

| # | Proposal | Ruling | What the HIS may say |
| --- | --- | --- | --- |
| P1 | 0x0B exists (reply form only, meaning unknown) | **Passes, without the reply form.** That a command exists on the bus is an interface fact, like HIS 80's other rows. The bytes the factory checks (0x5A, 0xA5, the sum), what follows on byte 2, and the version poll before it are stock data format and sequence: they stay RE-side. The FPGA image did not change with the pack (§1), so it is not known whether every radio's FPGA answers 0x0B or why V1.0.1 never sent it. | HIS 80 command table: "0x0B: exists (an 8-byte read in factory firmware V2.0.1, HIGH, rests on disassembly); meaning unknown; whether every FPGA answers it is not known. **MUST NOT** be sent." The MUST NOT is the same rule as for 0x05, 0x06, 0x09 and 0x0A, for the same reason. |
| P2 | The factory sends 0x05, 0x06 and 0x0A | **Does not pass.** This is stock behaviour (which commands, when, and in what order). The HIS 80 rule stands without it, and saying it adds no hardware fact. It could even read as "therefore safe", which the HIS must not imply. | Nothing. It stays RE-side. |
| P3 | PC2 and PA8/PC8 as unknown-role lines "to keep at their factory state" | **Passes as pins in use. "Keep at their factory state" does not pass.** The factory state is a stock-chosen value (review 12: at most PROBABLE, and it is still stock behaviour), and the two versions differ: PC2 is analog in V1.0.1 and an output in V2.0.1. That the pins are in use is a board fact. | HIS 80 (PC2) or HIS 85 (PA8, PC8), a "pins in use, role unknown" list: PC2 is an output in factory firmware V2.0.1 and left analog in V1.0.1 (HIGH); its role is not known (HYPOTHESIS: FPGA reset or reconfiguration). PA8 and PC8 are driven and read; PC8 is open-drain in V2.0.1 (HIGH); role not known. **New firmware leaves them at their reset state (not driven)** until the HIS gives them a role. That is the safe default, not a stock value, and V1.0.1 shows that PC2 left undriven is a state the radio ran in. No timings (the 750 ms and 100 ms stay RE-side). HIS 90 gets one row: the board connection and role of PC2, PA8, PC8 and PH13, from photos or the schematic. |
| P4 | PB14 at power-off differs between versions (no rule change) | **Does not pass as a HIS statement.** It is stock behaviour at power-off, and HIS 85's PB14 rule rests on the BU2506 datasheet, not on either factory power-off. One check that does pass: HIS 85 takes the chains' OE polarity "only from the power-off path". V2.0.1's power-off writes PA10 and PH10 at the same levels, so that basis is unchanged. | HIS 85 evidence line, optional: "factory firmware V2.0.1 sets the same output-enable levels at power-off (rests on disassembly); the OE polarity's tag is unchanged." Nothing about PB14. |
| P5 (gate) | PH13 driven in both versions, not in HIS 85 | It is a pin in use that the HIS does not list, the same case as PA8 and PC8. | Add PH13 to P3's list: driven by the factory firmware (HIGH), role not known, left at reset by new firmware. |
| P6 (gate) | HIS 15 "FPGA" | V2.0.1 adds evidence and changes nothing. | HIS 15 "FPGA" evidence: "neither factory image (V1.0.1, V2.0.1) carries an FPGA image or live code for an FPGA configuration flash (HIGH, rests on disassembly and a scan; see §1's limits)". The tag stays HIGH. |

These stay RE-side, with no HIS change:

- the T/R orders to TX and to RX;
- the waits;
- the bias-calibration routine (its steps, step size and period, over-current
  check, PF4 at its TX level while it runs);
- the DAC RESET order at start;
- the resync (0x01, 0x05, 0x06, the 40 skipped services, DRDY enabled after it);
- the init order and the version value polled;
- the bus pin speed;
- byte 9;
- the V2 transmit-buffer bookkeeping.

They are all sequences or values the factory firmware chose. HIS 80's "8/4/2/1
per DRDY" and the NCO offsets are unchanged in V2, so no tag moves. V2 adds no
independent evidence: it is the same vendor's code. HIS 85's T/R levels stay
PROBABLE, because the levels are unchanged and still come only from stock.

## Changes to the findings (wording, as in review 48)

| # | Where | Problem | Change |
| --- | --- | --- | --- |
| F1 | §1, "Neither version holds a bitstream or code that programs or verifies an FPGA configuration flash. FACT" | An absence is shown only within the method's reach. The sync-word list is a list. The entropy scan is in 4 KiB blocks. "No path relays flash opcodes over the FPGA bus" does not say what SPI3 and SPI6 drive. An FPGA configuration flash could sit on either of them. | Add the limits: "(static search: a bitstream in a format not in the list, or one split below 4 KiB, would not be found)". Name what SPI3 and SPI6 drive, as seen in the code. If that is not known, say that neither is shown not to reach a configuration flash. |
| F2 | §1, "So the FPGA keeps configuring itself from its own memory … (HIGH as before)" | It is HIGH as an inference. The FPGA's configuration source is in "Not settled statically", which is right. The sentence reads as a fact. | "So nothing in either image configures the FPGA; that it configures itself from its own memory stays HIS 15's HIGH inference". |
| F3 | §2, "0x0B … reads 8 bytes" | Nothing says whether the radios' FPGA answers it. V1.0.1 never sent it, and the pack carries no FPGA image. | Add: "the pack changes no FPGA image, so whether the FPGA of a radio that ran V1.0.1 answers 0x0B is not known (V2 waits for version 1.0.0 first; HYPOTHESIS: the FPGA was always able to)". |
| F4 | §3, "PA8 and PC8 … Role not known" and PC2 | Fine. | Add PH13 to "Not settled statically", beside PA8 and PC8. |

## Verdict

**Not cleared as is.**

- F1 to F4 are needed before the findings go to the coordinator and ON8ST. F1 and
  F2 matter most.
- The text may stay in re/analysis as RE text.
- For the HIS:
  - P1 passes without the reply form, with the MUST NOT;
  - P3 passes as "pins in use, role unknown, left at reset", not "factory state",
    with PH13 added (P5);
  - P4 passes only as the optional OE evidence line;
  - P6 adds HIS 15 evidence;
  - P2 does not pass.
- The HIS change comes as its own review.
- A diff check of the edited draft is enough.

## Diff check (emu's edit, same day)

I diffed emu's edited file, copied to `.work/clean-room/r50/v201-fpga-rf-findings-v2.md`,
against the reviewed copy. Emu's base copy (`v201-fpga-r50.md`) is byte-identical to
the reviewed copy.

Every changed line is F1 to F4 or the status line, and nothing else changed.

- **F1:** the method's reach is stated. The SPIs are named from cleared HIS:
  - SPI1 drives the RF chains (HIS 85);
  - SPI2 drives the PA bias DAC (HIS 85);
  - SPI6 drives the CH394 (HIS 40);
  - SPI3's device is not identified, so SPI3 is "not shown not to reach a
    configuration flash".
- **F2:** the sentence now reads "nothing in either image configures the FPGA
  (within the reach above)". Self-configuration stays HIS 15's inference.
- **F3** and **F4** are worded as asked.

For the HIS change (P6): the HIS 15 "FPGA" evidence line must carry F1's limits,
**including SPI3's unknown device**. Write it as: "no FPGA image or live
configuration-flash code in either factory image (HIGH, rests on disassembly and a
scan; the device on SPI3 is not identified)". A HIS 90 row for SPI3's device may
join P3's row.

**Diff check: CLEARED.** The findings may go to the coordinator and ON8ST. The HIS
change comes as its own review, with the rulings P1 and P3 to P6 above.
