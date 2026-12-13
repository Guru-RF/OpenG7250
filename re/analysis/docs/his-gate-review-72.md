# HIS gate review 72: fw/v2-m4 223fd17d..17ab7469, tb/v1.1 12842f5d..45951218

- Date: 2026-12-13. Reviewer: openg7250-gate. Asked by openg7250.
- Base: his/next 40d38eb1.
- Ranges asked:
  - fw/v2-m4 223fd17d..17ab7469. This starts at the cleared head (review 71), so there is no
    gap.
  - tb/v1.1 12842f5d..45951218. This starts at the cleared head (review 69), so there is no
    gap. The head 45951218 is local in g7250-tb; origin's tb/v1.1 is at aebf8118, an
    ancestor of it.
- The diffs are in `.work/clean-room/r72/`.

## fw/v2-m4

- **b8425c86.** The net task bounds a CH394 polling loop at `CHIP_POLL_LIMIT` = 200 reads,
  instead of the driver's 100000:
  - one access is about 10 µs, an SPI6 transaction at 16 MHz;
  - 200 reads come to about 2 ms, one tick gap;
  - a compile-time assert keeps 100 stuck accesses inside the watchdog.

  The 16 MHz is the product's own SPI6 prescaler (64 / 4, net.rs, already cleared). It is
  marked "not measured on the board yet". Nothing new comes from the HIS or from stock.
- **b74122ec.**
  - fw-m2's F1 and T1: a deferred datagram whose TX_WR or SEND write fails in `complete()` is
    counted lost and the error is returned. A send returns a previous non-timeout error
    instead of going ahead.
  - Gate 71 N1 is fixed. The text now reads "issues one SEND at a time per socket (HIS 40's
    documented flow)", and the model says "what the chip does with a second is not known".
  - The model's register names (Sn_CR, Sn_IR, Sn_RX_RSR, Sn_TX_WR) are the CH394 map in HIS 40.
- **17ab7469.** A merge of fw/v2-m1 8fd028c8 (cleared in review 71). `git show --remerge-diff`
  is empty, so it merged clean.

## tb/v1.1

- **8e727787.** Gate 67 N1 is fixed. TX_TR now cites HIS 85's keying table (TX levels
  PROBABLE); the values are unchanged.
- **258db21e, 45951218.** Before an arm on the emulator, the supply is set to 13.8 V and the
  PA temperature to 25 °C, as raw words from tb's simulated set.
  - The supply c of 20.475 (5 mV per count, N 4095) replaces 3.3 in the simulated P-SEN-1.
    It is labelled as the reference model's own conversion. It is not a board value.
  - 11.73–15.87 V is [G7250-MAN] (spec Table A3-2).
  - The under-voltage value of 10.5 V is the build's simulated value.
  - The 2 s supply inhibit is spec Table A3-2, 0091 (a).
- **aebf8118.** T-A3-47's emulator path stretches the store's first erase with `flash.fault`.
  - The store range 0x080C0000–0x080FFFFF (sectors 6 and 7) is the product's own layout. It
    is already in the cleared fw store crate and in tb's testlist-format.
  - BSY and QW are the H7 reference manual's flash status bits.

No stock value is used anywhere in these ranges.

## Verdict

**CLEARED.** There are no findings, and the N1 nits of gates 67 and 71 are fixed. Nothing
goes beyond his/next 40d38eb1 or comes from stock firmware. After the push, the cleared
heads are fw/v2-m4 17ab7469 and tb/v1.1 45951218, once 45951218 reaches origin unchanged.
