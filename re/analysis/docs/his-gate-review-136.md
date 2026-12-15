# HIS gate review 136: fw/v2-m4 c14d58d3..5e81fa58

Date: 2026-12-15. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The range starts at the cleared head m4 c14d58d3 (review 110), so there is no gap. On origin,
fw/v2-m4 = 5e81fa58.

- c14d58d3..7b918c61 is a fast-forward to fw/v2-m1 7b918c61. Every commit in it is cleared: the m4
  merge 5a33f2a7 (review 110) and 7b918c61 (review 115).
- `git log 5e81fa58 ^7b918c61 ^c14d58d3 ^96080ad3` lists only 5e81fa58, by on8st, whose single
  parent is 7b918c61.

### m4 5e81fa58 (ddc.rs, p2.rs, net.rs, forbidden.rs; +227 -4)

- A DDC0 slot sends at most one packet (ddc::DDC0_PER_SLOT). net.rs reads 1029 and checks 1027
  right after every tick, so both keep their 2 ms read bound under any load (0054, 0141).
- The rest waits in the ring for the next slot. The loop does not sleep while a packet's worth
  waits (Ddc0::backlog). At a load the SPI cannot carry, DDC0 gives way and the loss is counted.
- The compile-time budget at SPI_HZ 16 MHz:
  - one DDC0 packet: 1447 bytes plus 7 register accesses = 794 µs;
  - one 1029 read: 1455 bytes plus 6 register accesses = 788 µs;
  - together 1582 µs, under READ_BOUND_US = 2000 µs.
  - A const assertion ties the board's SPI_HZ to the budget's.

## Traceability of the figures

| Figure | Source |
|---|---|
| SPI_HZ 16 MHz | Already in board net.rs at 7b918c61, citing [HIS] HIS 40: 62 MHz is the chip's limit (VERIFIED), and about 17 MHz seen on the board link is the safe bound (MEDIUM, P-NET-1). 16 MHz is the firmware's own choice under that bound (PCLK4 64 MHz / 4). It is not a stock value. |
| CHIP_ACCESS_US 10 µs | Already in ddc.rs. The firmware's own estimate, "not measured on the board yet". |
| The 8-byte receive header | CH394DS1 §12.2.4 (HIS 40, VERIFIED). |
| The 3-byte SPI frame header | The CH394 SPI frame, already used by the g7250_ch394 driver. |
| Sn_RX_RSR, Sn_RX_RD, TX_FSR, TX_WR, Sn_CR, Sn_IR, RECV | CH394 register names (HIS 40, datasheet), already in fw. |
| The 2000 µs read bound | 0054 and 0141, product rules. |

## Checks

- Token scan (r67/scan.py): the hits are SPI6, the 16 MHz budget and the CH394 register names, as
  above. All are inside fw (product firmware may use cleared HIS facts), and none is new.
- No stock sequence, timing or value, EEPROM calibration or crystal value appears.
- Full line g7250-fw-m4 .work/logs/rgate-test-5e81fa58.log names 5e81fa58. It shows 230 "test
  result: ok" lines, 0 FAILED, EXIT 0 and DONE code 0.

## Verdict

CLEARED, no findings. The cleared head is now fw/v2-m4 5e81fa58. No findings are open.
