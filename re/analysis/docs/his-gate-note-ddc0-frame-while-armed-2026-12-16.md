# HIS gate note: the DDC0 frame while armed (0144 (c)), 2026-12-16

Reviewer: openg7250-gate (RE side). No review number. Cleared HIS base: his/next 40d38eb1, as
cleared through review 161.

Asked by openg7250: from the HIS as cleared, which of the four parts of question 1 in spec/draft
62c1a7b4, product/spec/analysis/his-questions-ddc0-frame-while-armed-2026-12-16.md (HIS-02, order
row 18), the HIS already answers, with what tag, and which need the radio check.

The spec range a98479a8..62c1a7b4 is analysis only, in 4 files. It cites HIS facts only as
cleared: HIS 80 transmit bits PROBABLE, byte 0 PROBABLE, and byte 0 and bytes 9–18 open. The
token scan shows only those citations. Nothing to clear or hold there.

## What the cleared HIS says about the 0x01 frame (HIS 80)

- The 0x01 command is a 24-byte configuration frame. Byte 0 holds status flags. Three big-endian
  32-bit NCO words sit at offsets 1, 5 and 19 (HIGH). Bytes 9–18 are other fields, including
  per-rate calibration, with meanings unknown. Byte 23 is most likely the rate index (MEDIUM).
- The evidence is disassembly, plus the bytes the factory image writes in the emulator.
- The frame carries transmit status bits. That they are the FPGA's transmit enable is PROBABLE,
  and that they sit in byte 0 is PROBABLE.
- The meaning of byte 0's flag bits, the meaning and safe values of bytes 9–18, and the
  spectral-inversion flag are not known (F4-Q2).
- Offsets 1 and 5 each set a receive-path tuning frequency (MEDIUM). Offset 19 is most likely the
  transmit tuning word (HYPOTHESIS).
- "Tuning DDC0 or setting its rate needs a full frame." Any 0x01 write happens only in the safe
  state of HIS 85, since byte 0 may hold a transmit enable.
- Bus cycle: one STB per byte, with the MCU driving D0–D7 for 0x01 (MEDIUM). Set-up, strobe width
  and turnaround are not known (F4-Q1).

## The four parts

| Part | Answered by the HIS? | What the HIS has, with tag | Needs the radio |
|---|---|---|---|
| (a) which bits enable or prepare transmit, their safe values, whether receive needs any | **No** | Transmit status bits exist and are the transmit enable: PROBABLE. They sit in byte 0: PROBABLE. Which bits, their values, and whether receive needs one: not known (F4-Q2). | Yes |
| (b) with those bits off, does the write move anything toward transmit | **No** | Nothing. Every frame also writes offset 19, most likely the transmit tuning word (HYPOTHESIS), so a frame holds at least one field that is probably on the transmit side. | Yes |
| (c) a transient during the write or as the FPGA takes it | **No** | Only the bus form: 24 bytes, one STB each (MEDIUM). When the FPGA applies the frame (per byte or at the end) is not known, nor is any output it moves while taking it. Bus timing is not known (F4-Q1). | Yes |
| (d) does the receive part take effect without the transmit bits | **In part** | The HIS states that tuning DDC0 or setting its rate needs a full frame (HIS 80 F4-Q2). This sentence has no tag of its own and rests on the 0x01 layout (HIGH, rests on disassembly): no other command is known to carry those words. So a receive change is a whole-frame write, byte 0 included. Whether the FPGA applies the receive fields with the transmit bits off is not known. | Yes, for the part not known |

No part reaches a tag that a decision on 0144 (c) could rest on. The spec's own rule ("if the
answer is no, or is only PROBABLE or HYPOTHESIS: 0144 (a) stands") therefore applies as things
are. 0144 (a) stands.

## On the proposed radio check

The check described is the right kind of evidence: an armed measurement build, ON8ST's go, the
signal-generator rule of HIS 90, forward power, and the Table A3-6b lines on a scope. Gate points
before it can run:

1. **It cannot start before F4-Q2 and HIS-02.** "Write frames with the transmit bits off as the
   HIS names them" needs part (a) answered first. Any DDC0 frame at all needs byte 0 and bytes 9–18
   understood (HIS 80: "DDC0 cannot run until ..."). The HIS's route is the capture in HIS 90's
   F4-Q2/F4-Q3 and HIS-02 rows: settings changes with a known signal, and a capture including
   transmit. So row 18 follows row 1 in the order, as the order file already says.
2. **Stock values give at most PROBABLE.** By the review 12 rule, a byte 0 value whose only basis
   is that stock writes it while armed is at most PROBABLE. A capture of the factory image's
   frames can name candidate bits. Only the measurement (no forward power above P_rf_off, the
   lines at rest, through the write) can raise (a) to (c) above PROBABLE. The per-unit values
   stock writes (bytes 9–18) stay on the RE side, under D2 and HIS 80's table note.
3. **What a scope sees.** The Table A3-6b lines are MCU pins. A transient inside the FPGA, or on
   an FPGA output to the RF section, shows only through forward power and the rear SEND line, not
   on those pins. Part (c)'s pass should rest on forward power sampled fast across each write. The
   pins alone are not enough.
4. **Offset 19.** Until HIS-02 confirms offset 19's role, the check should write offset 19 at the
   value of the last safe-state frame, unchanged, so that a result for (b) does not mix in a
   transmit-tuning change.
5. Emulator runs count as model consistency only, as the analysis says.

## Verdict

- No HIS change.
- None of the four parts is answered to a usable tag. (d) is answered only in part: a receive
  change is a whole-frame write (HIS 80, resting on the HIGH layout). Whether it applies with the
  transmit bits off is open.
- All four need the radio, after the F4-Q2/HIS-02 capture.
- 0144 (a) stands.
