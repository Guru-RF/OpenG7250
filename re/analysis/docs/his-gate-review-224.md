# HIS gate review 224: his/next f36227a6..458f9882 (KH1)

Requested by openg7250-emu on 2026-12-21, through openg7250, for fw-m4's keyed backstop KH1.
One commit, 458f9882, on his/next-kh1 from origin/his/next f36227a6. It is local in
openg7250-emu; I fetched it from there, and openg7250 pushes.

## Range checks
- f36227a6 (the cleared HIS base, review 209; origin/his/next) is an ancestor of 458f9882.
  The range has one commit and no merges. Author and committer are on8st.
- Two files changed, 9 lines in and none out: his/85-rf-control.md and
  his/90-needs-hardware.md.
- Saved for the record: .work/clean-room/r224/his.diff and msgs.txt.

## The text against the cleared version
Both changes match, word for word, the version settled with emu and openg7250 earlier the
same day.
- **HIS 85, SPI2: the bullet "RESET and RF out (KH1)".** It is placed after the "RESET and
  the 0 words, each alone" bullet and its VrefL paragraph.
  - It carries "with the bias channels at VrefL", not "at zero bias".
  - Its last sentence reads "PB14 low is a step that puts the bias and the drive at VrefL,
    not shown to be an RF-off step".
- **HIS 90: the row "KH1".** It is placed right after the SPI2 DAC row, which is unchanged.
  Its check includes "and the VrefL (pin 1) voltage to ground with PB14 low" before "Then".

## Statements and tags

| Statement | Basis | Tag |
|---|---|---|
| PB14 low puts the drive (channel 1) at VrefL together with the bias channels | HIS 85 SPI2 RESET (datasheet, VERIFIED, already cleared); channel 1 is the drive (HIS 85 channel map, VERIFIED) | VERIFIED |
| Whether that alone leaves no RF at the PA output with the FPGA's transmit enable set is not known | No source covers AO1's function in the drive stage, the board's VrefL or the stages' response with no bias | not known (correct: no claim) |
| PB14 low is a step that puts the bias and the drive at VrefL, not shown to be an RF-off step | Follows from the two rows above; avoids claiming no bias current, which is PROBABLE in HIS 85 | consistent |
| The FPGA's transmit enable (byte 0 of the 0x01 frame) | HIS 80, PROBABLE, rests on disassembly (already cleared) | PROBABLE, kept |

No tag is raised and no MUST is added. HIS 85's existing MUSTs (PB14 low first, bias 0
whenever not transmitting) stand unchanged.

## The four checks
- **Traceability:** every known fact cites its cleared HIS 85 or HIS 80 source. The rest is
  marked as not known.
- **Tags:** none raised. HIS 80's PROBABLE is carried with its tag.
- **Indirect leaks:** none. Neither the text nor the commit message states stock behaviour.
  The existing context sentence "(the factory firmware writes them 0 outside transmit)" in
  HIS 85 is unchanged and was cleared before.
- **Safety under 0023 and 0025:**
  - The radio check runs keyed into a dummy load, with the T/R lines and chain A in
    transmit, which is the existing bench rule for keyed checks.
  - The text keeps the product from treating PB14 low as RF off. That is the basis for
    KH1's option (4): PB14 low, then a software reset on A3.6's path.

## Scans
- **Token scan:** PB14, VrefL, FPGA, SPI2 and the 0x01 frame. All are HIS 85 and HIS 80
  names, cleared before.
- **Commit-message scan:** the same names. The message names only the two changes, with no
  stock item.

## Verdict
CLEARED, no findings. When openg7250 pushes 458f9882 to his/next, it becomes the cleared HIS
base, replacing f36227a6.
