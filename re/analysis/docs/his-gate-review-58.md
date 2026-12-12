# HIS gate review 58: emu's answer to fw-m4 on the CH394's maximum SPI clock

- Date: 2026-12-12. Reviewer: openg7250-gate. Asked by openg7250-emu.
- Base: his/next 7ca84726.
- Text under review: emu's four-line answer to fw-m4's question "does the cleared HIS 40
  (or CH394DS1) give the CH394's maximum SPI clock?". The answer goes to fw-m4 through the
  coordinator. A copy is in `.work/clean-room/r58/emu-answer-ch394-sck.txt`.

## Check

| Line | Content | Basis | Ruling |
|---|---|---|---|
| 1 | 62 MHz in SPI mode 0 or 3 is the chip's limit (CH394DS1 V1.2, p2; VERIFIED) | HIS 40's "SCK" bullet, word for word in substance | passes |
| 2 | The board link is not measured; the safe bound is about 17 MHz, the upper value seen in use on the board link (MEDIUM), until the link is measured | HIS 40's "SCK" bullet, same wording and tag. No source beyond HIS 40 is added, and no pin is named | passes |
| 3 | Within HIS 40, fw-m4 may raise SPI_HZ to about 17 MHz, not toward 62 MHz; higher needs the link measured on the radio | A direct reading of HIS 40's bound. It adds nothing | passes |
| 4 | On the emulator, SPI6 moves bytes at once at any clock, so a raise shows no effect | Emulator behaviour, stated as such. It makes no claim about the hardware. SPI6 is in HIS 40 | passes |

## Remarks (no change required)

- R1, for fw-m4 if useful. "About 17 MHz" is a bound, not a target. Which SCK values the
  product can actually reach is the product's own question. It depends on its SPI6
  kernel clock and the SPI prescaler of the public STM32H7 reference manual. The
  product's current 16 MHz comes from PCLK4 = 64 MHz divided by 4 (net.rs). The gate
  makes no ruling on the product's choice.
- R2, for emu (HIS owner). HIS 90's F2-Q1 row says "the maximum SPI clock is closed (62
  MHz, CH394DS1)". HIS 40 keeps the board link open ("until the link is measured"). A
  later HIS 90 change could split the row: the chip limit closed, and the board link
  above about 17 MHz still a radio check. This is a separate HIS change that goes through
  the gate. It is not needed for this answer.

## Verdict

**CLEARED.** The answer may go to fw-m4 as it is. It quotes only cleared HIS 40 and adds
no hardware fact and no stock behaviour.
