# HIS gate review 14 — his/next-tx 06e3ea6 (HIS 90: SPI1 chain B radio check)

Scope: `git diff 853fe36 06e3ea6 -- his` (emu worktree `.work/his-next-tx`,
local branch his/next-tx; base 853fe36 = origin/his/next, cleared at 13c95b3
by review 13). One file, `his/90-needs-hardware.md` (+2 −1):
- a new row, "SPI1 chain B: bit meanings and output enable";
- the signal-generator rule's heading now names that row.

## Findings

- **No new fact.** The "known" column repeats HIS 85 as it stands, with the
  same tags:
  - 24 bit, 3 bytes MSB first, latch PH12, OE PH10 (HIGH);
  - the segments and the exact bit meanings (MEDIUM to HYPOTHESIS);
  - OE polarity from the power-off writes, the basis HIS 85 already gives;
  - front end off in transmit (PROBABLE).

  Clean-room form OK: no code, no address, no stock sequence.
- **The check is sound and safe.**
  - It runs in RX, under the signal-generator rule: the generator goes
    through an attenuator rated for full transmit power, or is
    reverse-power protected; a dummy load sits on the other port; nothing
    keys.
  - Chain A's bit 7 stays clear in every frame, which keeps the HIS 85 MUST
    rule.
  - The transmit (off) value goes with the keying checks, into a dummy load,
    not here.
  - Raising PH10 with a known frame latched tests the active-low OE
    reading. Chain B carries only the receive front end, so dropping its
    outputs in RX is harmless.
  - Nothing touches the Control or the install path (0023, 0025).
- The heading change ("F4 rows, the chain B row") is right.

Nits, no change needed:
- Set the generator level low enough that the received signal stays in the
  linear range with the preamp on. Otherwise the gain step is compressed and
  misread.
- One bit at a time may leave no band-pass selected, or select an
  unexpected path. In RX, behind the rated attenuator, that is harmless; it
  only shows as a low level.

## Verdict

**CLEARED** at 06e3ea6 for his/next.

## Second half — his/next-tx 03fcf03 (HIS 85, 90: chain A bit order, latch edge, idle level)

Scope: `git diff 06e3ea6 03fcf03 -- his`: `his/85-rf-control.md` (+20 −1),
`his/90-needs-hardware.md` (+1).

### What passes

- **Clean-room form OK.** No code, no address, no stock sequence.
- **Bit order (HIGH).** One byte, MSB first, SPI mode 0, and "bit n" is bit n
  of that byte. This is the interface convention that the bit-to-output
  mapping (already HIGH) is stated in, and it matches chain B's. OK.
- **Latch edge, rising (MEDIUM).** The basis is an inference, the 74HC595
  kind is HYPOTHESIS, the part is not identified, and the datasheet check is
  named. OK. "A falling edge changes nothing; any rising edge latches what the
  register holds" is part-kind behaviour, under the same HYPOTHESIS.
- **Idle level high (MEDIUM).** Worded as an inference, like review 6 P3 for
  the ATU strobes. OK.
- **The PA10 rule** repeats the safe-state table. The open item in "Not
  specified" is fine.

### Findings

- **A1 — the shared shift path.** SCK PG11 and MOSI PD7 serve every SPI1
  device: chain A, chain B and the ATU latches, which differ only in their
  latch lines (HIS 85, "SPI1"). Whether chain A's shift register also sees
  the clock and data meant for chain B or an ATU latch is not known. If it
  does, it holds the last 8 bits shifted, whoever they were for, and the
  part-kind rule ("any rising edge latches what the register holds") makes a
  stray PA11 edge after another device's transfer set an arbitrary byte. That
  byte includes bit 7, the T/R line. "Raise PA11 only after the last bit has
  left SPI1" does not cover this. Add to the product rule, as a safety
  constraint:
  - a rising edge on PA11 only directly after a chain A frame, with no other
    SPI1 transfer in between;
  - whether chain A's register sees the other devices' transfers is **not
    known**.

  Add the check to the HIS 90 row:
  1. Latch a known chain A frame with bit 7 clear.
  2. Shift a chain B frame whose every byte has bit 7 clear and one of bits
     0–6 set.
  3. Give PA11 a rising edge and watch whether a filter relay changes.
- **A2 — the radio check must not enable unknown outputs.** The HIS 90 row
  says "shift a byte …, drive PA10 low, give PA11 a falling edge alone and
  then a rising edge". After power-up, the output latch content is unknown,
  so driving PA10 low before any latch can put bit 7 high. Reorder the check:
  1. With PA10 high, shift 0x00 and give PA11 a falling edge and then a
     rising edge. The output latch then holds 0x00, whatever the edge.
  2. Drive PA10 low. All outputs are now known and clear.
  3. Shift the test byte (bit 7 clear, one of bits 0–6 set). Give the falling
     edge alone, then the rising edge, and note when the relay switches.

  The same applies to the A1 check.

No stock behaviour is added. Safety under 0023 and 0025 is not touched.
Both findings protect the bit 7 MUST rule.

### Verdict

**CHANGES** at 03fcf03: A1, A2. A diff check on the revised commit is enough.

## A1 and A2 diff check — his/next-tx b15138a (on 03fcf03)

`git diff 03fcf03 b15138a -- his`: `his/85-rf-control.md` (+9 −3),
`his/90-needs-hardware.md` (+1 −1).

- **A1 done.**
  - HIS 85 names the shared lines (SCK PG11, MOSI PD7, with chain B and the
    ATU latches) and the unknown, and states the consequence (bit 7
    included).
  - The product rule now allows a PA11 rising edge only directly after a
    chain A frame, with no other SPI1 transfer in between. The PA10 rule
    stays.
  - HIS 90 names the unknown in the known column and has the shared-lines
    check. A change of relay means chain A sees the other transfers.
- **A2 done.** Every check starts with PA10 high and 0x00 latched by a
  falling and then a rising edge, and only then drives PA10 low. The
  shared-lines check runs after the same start.
- No new fact beyond the named unknown, and no stock behaviour. The tags
  are unchanged.

Nit, no change needed: in the shared-lines check, the known chain A frame
(0x00 after the start) and the chain B byte with one of bits 0–6 set
differ, so the outcome is visible as written.

**CLEARED** at b15138a (03fcf03 with b15138a) for his/next. With 06e3ea6,
review 14 is cleared at his/next-tx b15138a.
