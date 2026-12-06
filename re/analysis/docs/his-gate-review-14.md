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
