# HIS gate review 17 — his/next 3943e787 (HIS 85, 90: SPI2 DAC word, clock, load)

Scope: `git diff b2bab06d 3943e787 -- his`: `his/85-rf-control.md` (+68 −3),
`his/90-needs-hardware.md` (+1). Asked by openg7250-emu for fw-m3 (M4 S2-3).

Checked against the public Rohm BU2505FV/BU2506FV datasheet,
TSZ02201-0RLR0GZ10140-1-2 Rev.001, 11 Dec 2015 (fscdn.rohm.com
`bu2506fv-e.pdf`, SHA-256
775015ce0cb8b87b162230a2a4f57519bf9131f0e8b1c51e2f9b28bc5086f2bd; local copy
and text in `.work/bu2506/`, not committed).

| Claim | Datasheet | Result |
| --- | --- | --- |
| 14-bit word, 4-bit address D0–D3 then 10 data bits D4–D13 | pin 17 DI; Command Transmission, p8 | matches |
| address first, LSB first (D0 first on DI) | data timing diagrams, p8 | matches |
| 0001–1000 = AO1–AO8; 0000, 1011–1111 none; 1001, 1010 test on BU2506FV, MUST NOT select | address table and Note 8, p8 | matches |
| REVERSE: internal pull-up 25 kΩ typ.; open or high LSB first, low MSB first | Rup 12.5/25/37.5 kΩ and Note 5, p4; Notes 1 and 7, pp2, 8 | matches |
| code n gives VrefL + n × (VrefH − VrefL) / 1024 | output tables, p8 | matches |
| DI taken on the CLK rising edge | pin 16, p2 | matches |
| 10 MHz max; tCKL, tCKH ≥ 50 ns; tDCH ≥ 20 ns; tCHD ≥ 40 ns; tcr, tcf ≤ 50 ns | features p1; timing table p5 | matches |
| LD level-triggered; CLK MUST NOT change while LD high | "LD input", p5 | matches |
| tCHL, tLDH, tLDC ≥ 50 ns; tLDD 7 µs typ., 20 µs max (≤ 100 pF) | timing table p5 | matches |
| RESET ≥ 50 ns, latches low, shift register not cleared, no power-on reset | tRTL p5; "Power-on operation", p5 | matches |
| truth table swaps the pin numbers of RESET and REVERSE | truth table p5 against pin table p2 | matches (the datasheet's own error) |

The datasheet lines are right. The findings are about stock behaviour that
went in with them, one tag, and one safety gap that the datasheet itself
opens.

## Findings

**S1 (safety): RESET has an internal pull-up, so the outputs are unknown
until the firmware drives PB14.**
- Datasheet: pins 5 and 6 (REVERSE and RESET) are pulled up internally
  (Note 5, p4; "Pull-down resister", p5). There is no power-on reset (p5).
- So from power-on until the firmware drives PB14 low, a floating PB14 reads
  as RESET high ("Normal"). The latches of bias channels 2, 7 and 8 then hold
  unknown values. HIS 85's own safe-state table needs those channels at 0
  whenever the radio is not transmitting.
- The new line says only "MUST pulse PB14 low at startup before transmit can
  be enabled". That is too late and too weak.
- Change:
  - Driving PB14 low belongs to the first RF-section step of "Safe state at
    reset" (before any other RF-section pin). Keep it low until each bias
    channel has been written to 0, or release it only once nothing else can
    write the DAC before that.
  - State the window from power-on to that drive as a known exposure: bias
    unknown, board pull-down on PB14 not known.
  - Add to the HIS 90 row: with power off, PB14's resistance to GND (a board
    pull-down below about 1 kΩ, the datasheet's recommended value, would close
    the window).

**L1 (stock sequence): "The stock image pulses it low then high at init
(VERIFIED, disassembly)."**
- This is a stock init sequence, and it does not pass the gate. The product
  rule rests on the datasheet ("no power-on reset", tRTL) and needs no stock
  support.
- Change: delete the sentence.

**L2 (stock values): "the stock image writes codes 300 to 1000 to it".**
- The range is the set of values stock chose. It may also come from per-unit
  calibration: D2 keeps calibration content on the RE side, and HIS 85 itself
  says that transmit values "must be established by measurement".
- Change: delete the range. Keep "channel 1 (AO1, address 0001) is the drive
  level" at its existing tag. Keep "that AO1 reaches the PA drive stage" at
  HIGH.

**T1 (tag): the "Word on the radio" line is VERIFIED only as what stock
sends.**
- For the product, the word is right only if REVERSE is low, which is
  PROBABLE.
- Change: state the product word as the datasheet's REVERSE-low format,
  padded with two leading 0 bits to two 8-bit SPI frames. The padding is
  HIGH, from the 14-bit shift register: only the last 14 bits clocked before
  LD count, and the first 2 leave on DO. Give the format PROBABLE, with the
  strap. Name the disassembly only as the evidence for the strap.
- The byte formula and the bit-reversed address may stay. They follow from
  the datasheet once the strap is known.

**C1 (stock register value): "The stock image clocks SPI2 at 6.144 MHz
(VERIFIED, disassembly)."**
- A clock that stock chose does not pass as a fact.
- Change: write it the way HIS 40 handles the CH394 clock (review 11). The
  chip limit is 10 MHz (VERIFIED, datasheet). The board link (PB13, PB15,
  traces) is not measured, so the safe bound is about 6.1 MHz, the upper value
  seen in use on that link (MEDIUM), until the link is measured.

**H1 (HIS 90): the scope check of the PB12 pulse width and gap "while the
image writes the fan channel" measures stock timing.**
- Its result is stock behaviour and could not pass. The product needs only
  the datasheet limits, which the new HIS 85 lines already state.
- Change: drop that check. Keep the part marking and the REVERSE strap. Add
  PB14 (S1).
- For the strap: with power off, the pin reads through the internal pull-up
  to VCC (12.5–37.5 kΩ). A strap to GND reads near 0 Ω, while an open or
  high pin reads in the kΩ range.

## Points the requester asked about

- **REVERSE strap PROBABLE:** justified. The only basis is the order stock
  sends, so the review 12 standing rule caps it at PROBABLE.
- **The startup MUST on PB14:** justified, but too weak as written; see S1.
- **Datasheet numbers at part MEDIUM:** they may stay. The one datasheet and
  one timing table cover both the BU2505FV and the BU2506FV, so the numbers
  hold at family level (HIGH). Only the AO9 and AO10 test outputs differ by
  variant, and the line already names them. Nit, no change needed: the line
  could say "family HIGH" for the timing.

## Other checks

- **Indirect leaks:** none beyond L1, L2 and C1. The address and data bit
  orders are datasheet format, not a stock sequence.
- **Safety:** under 0023 (only the Main is replaced; CTRL stays idle), apart
  from S1, nothing in the lines raises transmit risk. Under 0025 (install from
  the Main), nothing is touched.
- **Leak scan of the added lines:** no 16-hex or longer runs, no addresses.
- **Commit identity:** 3943e787 has the on8st noreply address as author and
  committer.

**CHANGES** at 3943e787 (S1, L1, L2, T1, C1, H1).

## S1, L1, L2, T1, C1, H1 diff check — his/next 5c3fc6ce (on 3943e787)

`git diff 3943e787 5c3fc6ce -- his`: `his/85-rf-control.md`,
`his/90-needs-hardware.md` (one row).

- **S1 done.**
  - The SPI2 row now comes first in "Safe state at reset". It says to drive
    PB14 low before any other RF-section pin and to hold it until bias
    channels 2, 7 and 8 are written 0, or to release it only once nothing
    else can write the DAC. It names the power-on window as a known
    exposure: no power-on reset, RESET pulled up inside, board pull-down not
    known.
  - "SPI2" carries the pull-up (12.5–37.5 kΩ, datasheet p4) and the 1 kΩ
    pull-down note (p5). The PB14 pull-down is on the open list.
  - The row order is a safety order of ours, not a stock sequence.
- **L1 done.** The stock low-then-high init sentence is gone.
- **L2 done.** The code range is gone. Channel 1 is the drive level, as in
  the channel map, and AO1 reaching the drive stage stays HIGH.
- **T1 done.** "Word for the product" is PROBABLE with the strap, and the
  padding is HIGH. "REVERSE strap" is a line of its own, PROBABLE, with the
  disassembly named only as its evidence.
- **C1 done.** "SCK bound" has 10 MHz as the chip limit (VERIFIED, datasheet)
  and about 6.1 MHz as the board-link bound (MEDIUM), the same form as
  HIS 40.
- **H1 done.** The PB12 scope check is gone. HIS 90 keeps the part marking
  and the REVERSE strap (near 0 Ω against kΩ through the pull-up) and adds
  PB14's resistance to GND.
- **Nit taken.** The datasheet lines are tagged at family level (HIGH).
- No new fact beyond these, and no stock behaviour. The leak scan of the
  added lines is clean. 5c3fc6ce has the on8st noreply address as author and
  committer.

Nit, no change needed: the "PA drive channel" line is no longer wrapped to
the file's width after the edit.

**CLEARED** at 5c3fc6ce for his/next.
