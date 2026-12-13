# HIS gate review 67: clean-room check (fw/v2-m3, spec/draft, tb/v1.1)

- Date: 2026-12-13. Reviewer: openg7250-gate. Asked by openg7250.
- Base: his/next 40d38eb1.
- Ranges asked:
  - fw/v2-m3 1e14279a..b0010f4e;
  - spec/draft 7e4b018c..344c6729;
  - tb/v1.1 3f9622e7..132a720a.
- Each range was checked from its last cleared head. The diffs are in
  `.work/clean-room/r67/`.

## Scope and gaps

| Branch | Cleared head | Gap | Checked |
|---|---|---|---|
| fw/v2-m3 | 31498150 (review 66) | 0dd4a04e, 984fa47b, ca0d991d, d11c55b7, a7fec969, 51444f10, 86e9bd49, 83c910a8, 1e14279a | 31498150..b0010f4e: the gap, then 04528f3c, 6c96b03f, 7f46ae38, c58437e6, c766741a, 40d7a60b, b0010f4e |
| spec/draft | 6924ce9c (review 66) | 7e4b018c | 6924ce9c..344c6729: 7e4b018c, 03986252, 344c6729 |
| tb/v1.1 | 2ec3ddd8 (review 57) | 65eabf91, 8a8f1cb1, c43ea6da, 70162094, ec40b755, 611e5658, 5edcb99b, feabad28, 3f9622e7 | 2ec3ddd8..132a720a: the gap, then bbdf3a7f, e209e4b4, 132a720a |

## fw/v2-m3

- **0dd4a04e (F1, F2, N1).** The PA temperature filter now takes the exact first-order step
  1 - e^(-dt/tau). It uses integer scaling and squaring, with no overflow. A new time
  constant starts the filter afresh. This is the product's own mathematics. The time
  constant is still a board value (P-SEN-4); the build has none, except the emulator's
  simulated one.
- **ca0d991d, 04528f3c, a7fec969.** The 50 MHz entry takes P50 from the build's P-PWR-2, and
  only from a value that decodes. The AM field is 25 W or P50 / 4, whichever is lower (0087).
  LIMIT_SWR, LIMIT_PA_TEMP and C-3 tags 9 and 10 work once the build holds S2 and T3.
  - Only the emu-keys build holds a P-PWR-2. `BUILD_P_PWR_2` is `None` under
    `cfg(not(feature = "emu-keys"))` and is the `simulated` set under emu-keys.
  - The values seen in tests (90 W, S2 3.0, T3 70 °C) are that simulated set or test inputs.
    None of them is a board value.
  - A release still has 50 MHz at 0 W and no S2 or T3. The watch item on the key FACTS is
    unchanged.
- **6c96b03f, 40d7a60b (F1, M1, Q1).** The receive-frame builder keeps "RF off owed" until a
  frame with the transmit bits off is on the bus. A retune frame written meanwhile carries
  the bits off. A receive frame that sets a transmit bit is refused while the bits are on.
  Below SWR 1.0, the answer is BAD_VALUE or 48 (spec 7e4b018c). This is product logic; it
  does not use the bits' positions or the frame layout beyond what was already cleared.
- **984fa47b, d11c55b7, c58437e6.** These are a clippy fix, the internal code "pa-dac" in the
  spec's form, a stale comment, and the survivors of the mutation sweep as tests. Nothing
  touches hardware.
- **51444f10, 86e9bd49, 83c910a8, 1e14279a, 7f46ae38, c766741a.** These are T-A3 and T-B10
  host tests and the layout guards in `forbidden.rs` (T-A3-58).
  - The guards name these pins:
    - PH6 (PTT) and PH3, PH4 (KEY contacts): HIS 85, lines 238–242;
    - EXTI lines 3, 4 and 6: these follow from the pin numbers;
    - GPIOE for the FPGA bus and DRDY's line 10: HIS 80;
    - CH394 INT# on PC13 and RST# on PB5: HIS 40.
  - All are in his/next. The guards check that the product never configures or reads them.
  - The ATU word 0x1234 is a test value. HIS-08 appears only as "the reference model's".

## spec/draft

- **7e4b018c.** LIMIT_SWR 1 to 999, and tag 9 below 100, are not an SWR and are refused.
  This is an encoding rule.
- **03986252.** A3.9c: the TX_STATE push with reason 10 may follow the write's answer. This is
  a wire-order rule.
- **344c6729 (0138, proposed).** A T3 at or below T1 or T2 lowers them in force. Option (c)
  rejects a fixed floor because it would be "arbitrary without HIS-12"; no value is taken.

All of these are spec rules.

## tb/v1.1

- **65eabf91, 8a8f1cb1, bbdf3a7f.** These sync spec 7182a8db (0136, 0137) into tb. The
  simulated P-SEN-2 gives the PA temperature a raw range of 0..4000. It was agreed through
  openg7250, is labelled simulated, and stays in tb's simulated set. It is not a radio value,
  which is consistent with review 66's R1.
- **c43ea6da, 70162094, ec40b755, feabad28, 3f9622e7.** These are the emu-keys log lines, the
  rx_lost window, the overrun listen, Set IP and STREAM_STATUS rows, and B2.3-m's buffer
  order through sock.log (spec Table B2-2). They are bench-interface terms and spec tables.
- **611e5658, 5edcb99b, e209e4b4, 132a720a.** These are the keyed halves of T-A3-35, -56,
  -69, -71 to -75 and -77 on the emu-keys image. Their sources:
  - the drive DAC channel 1 is the build's choice (0086);
  - the bias channels 2, 7 and 8 are HIS 85;
  - the law drive × 1023 / 255 is the emu-keys build's own;
  - 12.5 MHz is a frequency outside every band;
  - the codes 682 and 341 follow from tb's simulated P-PWR-1.

  No stock value is used.

**Nit N1 (no change required for clearing).** In `t_emu_a3.py` line 165, `TX_TR = {"PF4": 0,
"PF6": 1, "PC7": 1, "PH11": 1}` gives "emu's keying trial, 12 Dec" as its source.
- The levels match HIS 85's TX table (lines 255–258), where each is PROBABLE.
- But the emulator is not a hardware source. A pass on the emulator only shows that the
  firmware drives what the emulator models. It does not confirm these levels on the board.
- Better: cite "HIS 85, TX levels PROBABLE", as the RX levels already cite HIS 85 through
  testlist-format.
- No leak: the pins and levels are all in his/next.

## Verdict

**CLEARED.** All three ranges are cleared, with the gaps included. Nit N1 needs no change
before clearing. Nothing goes beyond his/next 40d38eb1 or comes from stock firmware. The
build's P-PWR-2 stays emu-keys only, and release builds are unchanged with respect to the
key FACTS.
