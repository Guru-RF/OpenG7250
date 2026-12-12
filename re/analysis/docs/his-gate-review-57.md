# HIS gate review 57: clean-room check (fw/v2-m3 064e6de8..a0558f5b, tb/v1.1 d7792204..2ec3ddd8)

- Date: 2026-12-12. Reviewer: openg7250-gate. Asked by openg7250.
- Base: his/next 7ca84726.
- Ranges asked:
  - fw/v2-m3 064e6de8..a0558f5b: one commit, a0558f5b, the kernel clock mux check before
    the SPI bring-up;
  - tb/v1.1 d7792204..2ec3ddd8: two commits, 44699e4e and 2ec3ddd8.
- Both start points are the heads cleared in review 54, so there are no gaps. The diffs
  are in `.work/clean-room/r57/`.

## fw/v2-m3 a0558f5b

| Part | Content | Basis | Ruling |
|---|---|---|---|
| main.rs `spi123_clock_ok` | Reads RCC_D2CCIP1R.SPI123SEL and RCC_D1CCIPR.PERSEL and checks them against what clock_config sets (per_ck, HSI). Logs the values read when a bring-up is refused | The register and field names come from the public STM32H7 reference manual, through embassy's PAC. Per_ck and HSI are the product's own clock choice (HSI 64 MHz, no HSE; already in main.rs, review 54). No stock register value | passes |
| spi1.rs, pa_dac.rs | Refuse the first transfer, and with it the bring-up, unless the mux reads as set. This fails closed: chain A is not latched, and no DAC word is written | The product's own design. Chain A and the PA DAC on SPI1 and SPI2 are in HIS 85 | passes |
| net.rs | A log line with the values read | The product's own | passes |
| forbidden.rs | Pins the check before each bring-up | Product test | passes |
| tests/emu_keys_ptt.rs | Host test of the emu-keys PTT sequence: the relays first, the key steps after t_settle, the unkey | The step names are those of `emu_keys`, which this commit does not change; the SEND and bias-settle facts there are emulator-only and were reviewed earlier. The calibration values are tb's simulated set (P-PWR-5 bias codes 1, 2, 3, as in review 56). PTT is a P2 byte | passes |

The commit says the embassy driver reads the mux back and panics on a clock that is not
running. That is a statement about the driver, not about the hardware. The cause in the
trial was the emulator's RCC model, which emu fixed in 91807b0e (review 56). The product's
check is defensive and adds no hardware fact.

## tb/v1.1

- 44699e4e (T-A1-42): bursts placed outside the management port's borrow, using the IDENTIFY
  retransmission (A1.4, A1.11). These are spec and bench timings.
- 2ec3ddd8 (T-A3-80): the log is read after the session's last use, and the emu-keys step
  names are matched in either spelling. The step names are the product's own.

Neither commit names a pin, register value or stock behaviour.

## Verdict

**CLEARED.** Both ranges are cleared, and there are no findings. Nothing in them goes
beyond his/next 7ca84726 or comes from stock firmware. The watch item on the key facts is
not touched: the release build's FACTS are unchanged.
