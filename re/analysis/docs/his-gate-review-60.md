# HIS gate review 60: clean-room check (fw/v2-m3, fw/v2-m4, spec/draft)

- Date: 2026-12-12. Reviewer: openg7250-gate. Asked by openg7250.
- Base: his/next 447ddb9e.
- Ranges asked:
  - fw/v2-m3 7a90337e..fe0f7455;
  - fw/v2-m4 4c3d31ea..97c78315 (the BSRR write of D0–D7);
  - spec/draft cb1f937f..ef5962e4 (0136).
- Each range was checked from its last cleared head. The diffs are in
  `.work/clean-room/r60/`.

## Scope and gaps

| Branch | Cleared head | Gap | Checked |
|---|---|---|---|
| fw/v2-m3 | a0558f5b (review 57) | a2932387 (the emu-keys RF-off log once per burst) | a0558f5b..fe0f7455: a2932387, 7a90337e, fe0f7455 |
| fw/v2-m4 | dc8b8d3c (review 54) | none | dc8b8d3c..97c78315: 4c3d31ea, 97c78315 |
| spec/draft | a2674239 (review 54) | none | a2674239..ef5962e4: cb1f937f, 66b58df6, ef5962e4 |

## fw/v2-m4

- **97c78315: `fpga_gate::bsrr_d0_d7`.** Builds one GPIOE BSRR word: the set bits 0–7 for the
  1 bits of the byte, and the reset bits 16–23 for its 0 bits. It is host-tested on every
  byte.
  - D0–D7 on PE0–PE7 is in HIS 80 (pin table).
  - The BSRR layout comes from the public STM32H7 reference manual.
  - Writing all eight pins at once was already the product's choice (review 52 N1, comment
    fixed in 65186324).
  - No new bus timing or order is added.
- **97c78315: the static read buffer.** The DRDY handler reads into a static buffer. This is
  the product's own code.
- **4c3d31ea: sensor conversion with interrupts on.** P-SEN-1 and P-SEN-6 now use
  thread-mode mutexes. It cites emu's trace: DRDY was held off 20 to 24 µs at every P2 tick,
  and the PC was in the product's own code. These are product and emulator facts. A test in
  forbidden.rs pins the change.

## fw/v2-m3

- **a2932387: the emu-keys RF-off log.** A failed RF off is logged once per burst
  (`RfOffNotes`). The RF-off "FPGA no-op" stays the emulator's simulated SEND; FACTS do not
  change.
- **7a90337e: fw-m2's review of a0558f5b.**
  - R1: `rf_path::Board::new` gives PA11 no edge if chain A's 0x00 could not be shifted
    out. This rests on HIS 85: PA11 is chain A's latch, its rising edge latches (MEDIUM),
    and the power-on content is unknown.
  - L1: the mux log line once per start. G1: the guards. T1: a refused chain A frame keeps
    every key step out.
  - All of this is the product's own fail-closed design.
- **fe0f7455: P-PWR-1 drive maps per band into the key path.** Up to 32 points (Table P-1).
  A band whose power falls with drive gets no map and a cap of 0.
  - The numbers are spec encodings and tb's simulated 150 W map.
  - 14.2 MHz and drive byte 345 are P2 spec values.
- No file in the range touches `keyseq::FACTS` or names a pin beyond HIS 85.

## spec/draft

- **cb1f937f: the emu-keys run table.** A row for the first keyed trials ("not counted").
  - It describes them in bench terms (PA bias, T/R lines to TX, chain A enabled,
    `rf_off.fail`, FAULT 19), with no pin names or values.
  - E-PINS (89f8af03) was reviewed in review 39.
- **66b58df6 and ef5962e4: decision 0136.** P-PWR-1's power must not fall as drive rises
  (a flat top is allowed); otherwise status 48. The A3.4 rule 4 cap is the highest drive
  mapped at or below L. These are calibration-record rules; neither carries a hardware fact.

## Verdict

**CLEARED.** All three ranges are cleared, with the gap included, and there are no
findings. Nothing in them goes beyond his/next 447ddb9e or comes from stock firmware.
Watch items are unchanged: FACTS are not touched, and SEND, the transmit enable bits and
the bias settle stay emulator-only.
