# HIS gate review 61: clean-room check (fw/v2-m4 97c78315..c0672dec, fw/v2-m3 fe0f7455..7ffe8cfb)

- Date: 2026-12-12. Reviewer: openg7250-gate. Asked by openg7250.
- Base: his/next 447ddb9e.
- Both start points are the heads cleared in review 60, so there are no gaps.
- The diffs are in `.work/clean-room/r61/`.

## fw/v2-m4

| Commit | Content | Basis | Ruling |
|---|---|---|---|
| 4097be73 | ddc0_path host test: rx_lost is never above the numbers missing from the stream | Product logic (B11.7) and emu's T-B11-18 | passes |
| 7055069e | A DDC0 packet's data goes to the CH394 by BDMA through an SRAM4 buffer while the next packet is packed. TX_WR and SEND follow at the next access to the chip | SPI6, BDMA and SRAM4 as in the public STM32H7 reference manual. TX_WR and the socket SEND command follow the W5500-compatible register map (HIS 40, CH394DS1). The order is the product's own `udp_send`. "SEND" is the CH394 socket command, not the key-path SEND line. 722 µs at 16 MHz is the product's own SPI_HZ | passes |
| 85e3b57f | fw-m2's review of the deferred write: Drop finishes a kept transfer, a failed deferred send is counted and lost | Product logic. The ch394 model tests reuse the existing model (CHIPV byte 0x04 there is the model's value, already in the crate; HIS 40: the value on the radio is unknown, do not rely on it, and the product does not rely on it) | passes |
| c0672dec | `Packer::fill`: the raw 0x04 bytes are copied as a block, the halves are swapped under P-RX-2's I/Q-swap flag, and Q is negated under the spectral-inversion flag. A host test shows it gives the same packets as the per-sample path for every flag combination | HIS 80 F4-Q4: big-endian 24-bit values, two per sample, which is I and which is Q not known. The product keeps that unknown as a per-unit P-RX-2 flag, as before; its behaviour is unchanged. The PCs 0x080435A2..0x08043706 are in fw-m4's own image | passes |

## fw/v2-m3

- **7ffe8cfb (0136 (a)).** A P-PWR-1 whose forward power falls between points does not
  decode. It gets 48 at SET_CALIBRATION, is not held at start, and the radio stays
  NOT_CALIBRATED. A flat top is accepted, and on a flat top at L the cap is its lowest
  drive. These are spec rules (Table P-4, A3.4 rule 4) and test values.

## Verdict

**CLEARED.** Both ranges are cleared, and there are no findings. Nothing in them goes
beyond his/next 447ddb9e or comes from stock firmware. The key FACTS are not touched.
