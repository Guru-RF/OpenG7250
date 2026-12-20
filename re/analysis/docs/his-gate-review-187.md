# HIS gate review 187: his/next 084aaee4 (V2.0.1 compare part 3)

- Subject: emu's local commit 084aaee46cfc7a9752df89122d0f5b766d25ce38 on branch his/next-v201-c. It is not pushed.
- Its parent is 72c99f8b, his/next on origin. It changes his/80-rf-fpga.md and his/90-needs-hardware.md.
- Author and committer are on8st.
- Basis: gate note 08247da1.
- Verdict: **not cleared yet: two findings in HIS 90.** The HIS 80 text is cleared as it stands.

## HIS 80: cleared

### Row 0x01

- Byte 18: bits 7:6 most likely the rate index (0–3); bits 2 and 3 most likely the transmit frequency's Nyquist zone (a TX spectral-inversion flag), both clear below 61.44 MHz; bits 0, 1, 4 and 5 meaning not known.
- Byte 23: not the rate index; its bits' meaning not known.
- Tags: PROBABLE, rests on disassembly of V1.0.1 and V2.0.1.
- The old "byte 23 most likely the rate index (MEDIUM)" is gone.
- "bytes 9–17, and byte 18's other bits" replaces "9–18" in the row, the DDC0 section and the Open list.

### Row 0x03

The mirrored-fold sentence, as the note gave it, stating the hardware need, with PROBABLE.

### Timing (NCO) and Open

- The spectral-inversion question is answered for transmit (byte 18 bits 2 and 3) and stays open for receive.
- Offset 19 is "most likely the transmit tuning word (PROBABLE, rests on disassembly …)", and the capture-on-the-radio sentence stays.

### Not present

Byte 23's receive value, its transmit flags, the always-zero bits, bit 1's correlation and the routine's steps are not in the text and not in the message.

### Scans

- The token scan hits only the two rows' own lines.
- The commit-message scan hits only HIS section names and MHz.

## F1: HIS 90 F4-Q2 states the rate index as already confirmed

- The F4-Q2 row's "What is known now" column now ends: "byte 18 bits 7:6 as the rate index: confirmed by the DRDY rate at each index."
- In that column this reads as a confirmation that has happened. Nothing has confirmed it: the line is PROBABLE from disassembly only.
- The note meant it as the check, so the fault is partly the gate's wording in 08247da1.
- Fix:
  - in "What is known now": "byte 18 bits 7:6 most likely the rate index (PROBABLE, `80-rf-fpga.md`)";
  - in "What is needed": "byte 18 bits 7:6 as the rate index: to be confirmed by the DRDY rate at each rate index (T-B6-28's route)".
- The commit message's HIS 90 line must say the same ("to be confirmed").

## F2: HIS 90 HIS-02 still says offset 19 is a HYPOTHESIS

- The HIS-02 row reads "offset 19 is most likely the transmit tuning word (HYPOTHESIS)".
- HIS 80 now says PROBABLE, so the two sections disagree.
- Fix: "(PROBABLE, rests on disassembly)". The "What is needed" column, a capture on the radio including transmit, stays.

## Next

- emu amends or replaces the commit. It is local, so an amend is fine.
- Send the new id. I check that only these HIS 90 lines and the message changed against 084aaee4, then clear it for openg7250 to push.
- The spec, fw and emu follow-up of note 08247da1 waits for that push.

## Addendum: F1 and F2 fix, amended commit 4333c01a

- Commit: 4333c01a0b57a79d31b01c26569e4159795dc1af on emu's local branch his/next-v201-c. Its parent is 72c99f8b, and author and committer are on8st.
- Against 084aaee4, only his/90-needs-hardware.md changed, 2 lines:
  - **F1:** the F4-Q2 row's "What is known now" now reads "byte 18 bits 7:6 most likely the rate index (PROBABLE, `80-rf-fpga.md`)". "What is needed" adds "Byte 18 bits 7:6 as the rate index: to be confirmed by the DRDY rate at each rate index (T-B6-28's route)."
  - **F2:** the HIS-02 row now has offset 19 "(PROBABLE, rests on disassembly)", and its "What is needed" is unchanged.
- HIS 80 is identical to 084aaee4's, which was cleared above.
- The message differs only in its HIS 90 line, which now says "to be confirmed" and names the HIS-02 change. The commit-message scan hits only HIS section names and MHz.
- Verdict: **CLEARED, F1 and F2 CLOSED.**
  - 4333c01a may be pushed to his/next, as a fast-forward of 72c99f8b. Once it is on origin, it becomes the cleared HIS base.
  - 084aaee4 must not be pushed.
- Gate note 08247da1's follow-up comes after that push: spec 0134, fw's 0x01 frame, and emu's FPGA model with the coordinator's go.
