# HIS gate note: V2.0.1 RE compare, part 3 (0x01 bytes 18 and 23, offset 19, the 0x03 order), 2026-12-20

- From: openg7250-emu, on the same basis as parts 1 and 2: the stock images V1.0.1 and V2.0.1, disassembled, with no radio. The frame layout is the same in both.
- Cleared HIS base: his/next 72c99f8b.
- Rules applied:
  - Only hardware facts pass, at most PROBABLE when the only basis is the stock firmware's use (review 12).
  - The stock firmware's own values, conditions and sequences stay on the RE side.
  - Safety under 0023 and 0025.
- Verdict: items 1, 2, 3 and 4 pass in part, as worded below. They come as one his/next commit for gate review.
- Item 1 **corrects HIS 80**, and it has product consequences, listed at the end.

## 1. The rate index is in byte 18 bits 7:6, not byte 23

### Passes, PROBABLE, rests on disassembly of V1.0.1 and V2.0.1

- "Byte 18 bits 7:6: most likely the rate index (0–3)."
- The basis: the frame builder writes there the same index that sets the 8, 4, 2 or 1 RX reads per DRDY. That is a direct reading of where the frame takes the index from.
- "Byte 23: not the rate index; meaning of its bits not known."
- HIS 80's line "byte 23 most likely the rate index (MEDIUM)" is withdrawn. The reason goes in the commit: a direct reading of the frame builder.
- The emulator's product frame (byte 18 0x00, byte 23 0x03 at rate index 3) shows how the old reading could arise. That frame is our own firmware's.
- The bytes 9–18 clause becomes "bytes 9–17, and byte 18's other bits: other fields incl. per-rate calibration (meanings unknown)". F4-Q2's "safe values … not known" stays for all of them.
- HIS 90's F4-Q2 row adds: "byte 18 bits 7:6 as the rate index: confirmed by the DRDY rate at each index (T-B6-28 route)".

### Does not pass

- byte 23 reads 0x03 whenever the stock firmware is not transmitting;
- its two flags while transmitting;
- "bits 2 to 7 always 0".

These are stock values and conditions. In particular, "0x03 in receive" must not become a value our firmware copies.

## 2. Offset 19 is the transmit tuning word

### Passes, PROBABLE, rests on disassembly

- Raise HIS 80's "offset 19 most likely the transmit tuning word" from HYPOTHESIS to PROBABLE.
- The basis: one routine turns the transmit frequency into this word, on the 122.88 MHz scale and fold that HIS 80 already gives (MEDIUM).

### Does not pass

The routine's other actions (the swap flag of item 3, byte 18's bits of item 4) do not pass as stock steps. Only their hardware meaning does, below.

## 3. The 0x03 I/Q order and the mirrored fold

### Passes, PROBABLE, rests on disassembly, with the sampling fact public

For the 0x03 row: "In an even Nyquist zone of the 122.88 MHz scale (transmit frequency above 61.44 MHz, mirrored fold) the transmit spectrum is mirrored, and the FPGA most likely does not undo this itself: the two values' order must be swapped there (PROBABLE, rests on disassembly). Below 61.44 MHz no swap. Which value is I is not known."

- The mirror in an even zone is a public sampling fact.
- That the FPGA leaves the swap to the host is the inference from the factory firmware's swap, so it is PROBABLE.

### Does not pass

The phrase "the factory firmware swaps …" as a stock step does not pass. The line states the hardware need, not what the stock firmware does.

## 4. Byte 18 bits 2 and 3, and bits 0, 1, 4 and 5

### Passes, PROBABLE, rests on disassembly

- "Byte 18 bits 2 and 3: most likely the transmit frequency's Nyquist zone of the 122.88 MHz scale (a spectral-inversion flag for the transmit path), both clear in the first zone (below 61.44 MHz)."
- This is a frequency-determined encoding, a property of the hardware path, not a tuning choice. So it passes like byte 0's bit 2.
- It answers HIS 80's Open line for the transmit side. The receive side's spectral-inversion flag stays "not known".
- "Bits 0, 1, 4 and 5: meaning not known."

### Does not pass

"Bit 1 set when not transmitting, like byte 0's RX bit" does not pass. It is a stock condition and only a correlation, so bit 1 stays "meaning not known". A second RX enable would be a HYPOTHESIS at most, and it is not needed in the HIS.

## Safety (0023, 0025)

- No radio hazard arises now. No product image writes a real 0x01 frame on the radio until the bus permit (`fpga_gate::CLEARED`, now None) and P-RX-2 exist (docs/ddc0-bring-up.md section 0).
- On the radio, a frame with the rate in byte 23 would most likely run the FPGA at rate index 0 (384 kS/s) where 3 is meant. So this correction must be in the HIS, the spec and fw before any bus permit.
- Byte 0 bit 2 MUST stay clear, as in review 186, and byte 18's unknown bits keep F4-Q2's "safe values not known".

## Product consequences (for openg7250; none of this is done here)

1. **HIS.** One his/next commit with the lines above, for gate review.
2. **Spec.** Decision 0134 (H1 to H6: "byte 23 the rate index") and any frame text in the spec must follow. A spec change goes through the spec session.
3. **fw.** The emu-ddc0 build's frame (net.rs's TEST line names "byte 23 the rate index") and the 0x01 frame builder must follow the spec.
4. **emu.** The FPGA model takes the rate index from byte 23, after HIS 80. It should follow the corrected HIS once the his/next commit is cleared and pushed, with the coordinator's go, as emu says. The gate agrees that the model must follow the HIS.
5. **Order.** HIS first, then spec, emu and fw together. Otherwise every DDC0 count runs on a frame layout the HIS no longer holds.
