# HIS gate review 15 — his/next-tx 5259a12 (HIS 85, 90: the ATU latches)

Scope: `git diff 150a83b 5259a12 -- his` (emu worktree `.work/his-next-tx`,
local branch his/next-tx): `his/85-rf-control.md` (+22),
`his/90-needs-hardware.md` (+1). The base b15138a was cleared by review 14.
150a83b between them is status-only (`README.md`, `ROADMAP.md`,
`his/README.md`, naming b15138a and review 14), with no hardware content.

## What passes

- **Clean-room form.** No code, no address, and nothing of the stock tuning
  engine or its sequence.
- **Data bus.** It is the same SPI1 SCK and MOSI, one byte per latch, MSB
  first, mode 0 (HIGH, on the same basis review 14 accepted for chain A). The
  strobe is the only select line.
- **Output enable.** None is known, so the outputs follow each latched byte
  (MEDIUM).
- **Latch edge and shared lines.** The rising edge is MEDIUM, with the part
  not identified. The A1 rule from review 14 is carried over.
- **Fields.** PD13 has the network style, in line or bypass, and the antenna
  select. PG2 is the L bank and PG5 the C bank. These are MEDIUM, from the
  firmware analysis, with "no relay observed" stated, in line with the
  existing HIS 85 tags (chain B's meanings, and the antenna select already
  in "Antennas"). The binary weights are HYPOTHESIS. Bits 6–7 have no known
  function.
- **Safe value and power-on state.** No safe value and an unknown power-on
  state, with the existing rules unchanged.
- **Radio checks.** The checks for the part markings, the per-bit edge and
  relay map, and the shared lines are sound.

## Findings

- **M1 — the C bank order, as wiring.** "The C value goes out with its bits
  mirrored (bit 0 of the value is bit 7 of the byte)" describes how the stock
  firmware holds and converts its own C value. That is a stock data format,
  not wiring. State only what the board does, for example: "PG5's elements
  are wired in the reverse bit order of PG2's: the element PG2 switches with
  byte bit n has its rank on PG5 at byte bit 7−n (MEDIUM, from the firmware
  analysis; with the weights HYPOTHESIS, 'rank' means the element's place in
  the bank)". Do the same in the HIS 90 known column ("with the bit order
  reversed" may stay there). The analyser check that settles it stays.
- **N1 — the paired PD13 bits, as a constraint, not as stock values.**
  - "Bits 0–1 the network style (one of the pair set)" passes on the
    combinations the stock firmware writes. That is a stock register value.
  - What the product needs is the hardware question: what happens with both
    bits 0–1 set, or with bits 2–3 unequal, is **not known**. Two relays may
    then fight, or the network may be left half switched.

  State it as a constraint (HYPOTHESIS): until the radio check maps the
  relays, write neither both bits 0–1 set nor bits 2–3 unequal. Keep the
  field meanings as they are.
- **H1 — no ATU switching under RF.** These latches drive relays in the
  antenna path (the L and C banks, in line or bypass, and the antenna
  select). Like the T/R relays (review 12 K4), they must not switch while RF
  is present. Contacts switched hot can weld or arc, and an open antenna path
  under drive can harm the PA. Add it under the keying constraints or the ATU
  bullet, as a safety constraint (PROBABLE, hardware basis: relays in the RF
  path):
  - no write to PD13, PG2 or PG5 while RF drive is applied;
  - after a write, no RF drive until the relays have settled;
  - the settle time is not known (radio check: a contact-closure or
    forward-power trace against the strobe edge, into a dummy load).

  The fw 0127 board half will drive these latches, so this is needed now.

Nits, no change needed:
- The HIS 90 checks are the bench exception to "never pulse them until
  confirmed". The conditions say so in effect: RX, dummy loads on both ports,
  no RF. One sentence naming the exception would help the reader.
- The antenna analyser cannot take reverse power the way the
  signal-generator rule's attenuator can. With an analyser on the port, the
  no-transmit rule is the only guard. Say that the analyser goes on only
  with the firmware that cannot key (RX-only).

Safety under 0023 and 0025: not touched.

## Verdict

**CHANGES** at 5259a12: M1, N1, H1. A diff check on the revised commit is
enough.

## M1, N1 and H1 diff check — his/next-tx 1a0f173 (on 5259a12)

`git diff 5259a12 1a0f173 -- his`: `his/85-rf-control.md` (+14 −8),
`his/90-needs-hardware.md` (+1 −1).

- **M1 done.** PG5's elements are wired in the reverse bit order of PG2's:
  byte bit n on PG2 matches rank 7−n on PG5 (MEDIUM). The weights remain
  HYPOTHESIS. The stock value format is gone from HIS 85 and HIS 90.
- **N1 done.** "One of the pair set" is gone. The constraint (HYPOTHESIS) is
  that the effect of both bits 0–1 set, or of bits 2–3 unequal, is not known,
  so neither is written until the relay map is done. The field meanings are
  unchanged.
- **H1 done.**
  - The safety constraint is PROBABLE, on the hardware basis (relays in the
    RF path): no write while RF drive is applied, and no drive after a write
    until the relays have settled. The settle time is not known.
  - HIS 90 has the settle-time check: contact closure against the rising
    strobe edge with no RF, or forward power into a dummy load at low drive,
    started at stepped delays after the edge, and never a write under drive.
- **Nits taken.** The bench exception to "never pulse them" is named in HIS 85
  and HIS 90. The analyser goes on only with RX-only firmware.
- No new fact beyond these, and no stock behaviour.

Nit, no change needed: the forward-power variant of the settle check
transmits. It does not fall under the row's opening conditions ("in RX, no
RF, no PTT"). It belongs with HIS 85's keying checks: dummy loads on both
ports, chain B's front end off, and the bias at its transmit value only for
the test. The contact-closure variant needs no RF and is the one to run
first.

**CLEARED** at 1a0f173 (5259a12 with 1a0f173) for his/next.
