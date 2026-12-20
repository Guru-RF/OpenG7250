# HIS gate note: V2.0.1 RE compare, part 1 (HIS 80 proposals), 2026-12-20

- From: openg7250-emu, with ON8ST's go through openg7250 (Q2 B).
- Sources: the stock main-unit images V1.0.1 and V2.0.1, decrypted and disassembled, with no radio.
- Cleared HIS base: his/next 40d38eb1 (HIS 80 as there).
- Rule applied:
  - Only hardware facts pass.
  - Stock behaviour never passes: its sequences, timings, chosen values, defaults, orders and internal data handling.
  - A fact whose only basis is that the stock firmware drives it is at most PROBABLE (review 12) and is tagged "rests on disassembly".
  - Safety under 0023 and 0025.
- Verdict per item: 1 passes in part, 2 passes in part, 3 does not pass beyond what HIS 80 has, 4 does not pass. Details below.
- Nothing here is HIS text yet. A HIS change comes as a his/next commit for gate review.

## 1. The 0x01 frame's byte 0 (F4-Q2, 0144 (c))

### Passes as a hardware fact, PROBABLE, rests on disassembly (V1.0.1 and V2.0.1 alike)

- Byte 0 bit 2 is most likely a transmit enable of the FPGA.
- Byte 0 bit 0 is most likely a receive enable.
- Bits 1 and 3 to 7: meaning not known.

### Must go with it (safety)

HIS 80 already says that byte 0 "may hold a transmit enable, which is not excluded". With bit 2 now the likely one, the HIS line should say:

- new firmware MUST keep bit 2 clear in every 0x01 write outside a key sequence that has passed every A3 condition;
- every 0x01 write stays under the safe-state rule of HIS 85, as now;
- bit 0's effect is a radio check (HIS 90).

### Does not pass

These are the stock firmware's choices, conditions or values, and they stay on the RE side:

- when the stock firmware sets or clears each bit (while transmitting, while receiving, a full-duplex configuration, the mode 11 case);
- the conditions for bits 4 and 7;
- the stock value of bit 1 ("always 0");
- how V1.0.1 and V2.0.1 form "transmitting".

"Bit 1 = 0" in particular would hand the product side a stock-chosen value as a safe value, and F4-Q2 says safe values are not known. Bits 1 and 3 to 7 go in as "meaning not known". Their safe values stay a radio question (F4-Q2).

### The question about mode 11

Mode 11 is the stock firmware's own mode numbering, an internal state value. It is not a hardware fact. Whatever it turns out to be, it stays RE-side and does not enter the HIS. The gate has no record of it: no RE doc in re/analysis names it.

If it matters for the bit meanings, the question for the RE side is which radio function the stock firmware runs in mode 11 in which it wants both enables clear. That would be a hint for the radio check of bits 0 and 2, not a HIS line.

## 2. The TX I/Q write (command 0x03)

### Passes, PROBABLE, rests on disassembly

- In each 0x03 sample's two signed 24-bit values, each value is sent most significant byte first.
- The I/Q order is not known (HIS 80 says the same for the 0x04 read).

This matches the 0x04 row's big-endian line, which has the same kind of evidence. HIS 80's 0x03 row already has "two signed 24-bit values per sample" (cleared, review 170).

### Does not pass

- "One sample per DRDY": this is the stock firmware's pacing. Whether the FPGA needs TX samples paced by DRDY, and at what rate, is not shown by the fact that the stock firmware does so. It goes into HIS 90 as an open F4 question, "TX sample pacing against DRDY: not known; radio check", not as a fact.
- The float tables, the 8388607 scaling and the run-time order flag: these are the stock firmware's internal data handling.
- "Zeros per DRDY with no TX samples": this is a stock default in transmit. It would hint a fill behaviour for our firmware. It does not pass, and our firmware's behaviour comes from the spec (B10.7).
- "8, 4, 2 or 1 RX samples per DRDY": this is already in HIS 80, so nothing changes.

## 3. Command 0x0b (V2.0.1)

HIS 80 at 40d38eb1 already has it: "exists in factory firmware V2.0.1: an 8-byte read (HIGH, rests on disassembly); meaning unknown; whether every FPGA answers it is not known … MUST NOT be sent". That stays as it is.

The following do not pass:

- the answer's header bytes and checksum, which are the stock firmware's acceptance check;
- the field layout the stock firmware keeps;
- the start order (after 0x08, before 0x06 and 0x0a);
- "0x08 must give 1.0.0 or the start loops".

These are stock sequence and validation. Our firmware must not send 0x0b, so nothing on the product side needs them. The FPGA version value comes from the radio check of 0x08, not from what the stock firmware expects.

## 4. 0x05, 0x06, 0x09 and 0x0a

- The stock firmware's start-up sends 0x06 and 0x0a, and that is stock sequence. It stays RE-side.
- HIS 80's "MUST NOT be sent" for our firmware is unchanged.
- No HIS line is needed. A note "the stock firmware sends them" would add stock behaviour and no hardware fact.

## Leaks and tags

- In the proposed text, the numbers 8388607, 1.0.0, 0x5A, 0xA5, mode 11 and the bit conditions are all stock-specific, and none of them may enter the HIS.
- The passing lines carry PROBABLE and "rests on disassembly", and they name both versions.
- The notes and disassembly stay in the emulator's .private (v201/notes.md), uncommitted, as emu says.
