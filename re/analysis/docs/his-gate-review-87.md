# HIS gate review 87: tb/v1.1 ca344da8..21a84a9e and emu/bench 195e9617..62499f69

Date: 2026-12-13. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

- tb/v1.1 ca344da8..21a84a9e: one commit, 21a84a9e, no merge. ca344da8 is the cleared head
  (review 83), so there is no gap.
- emu/bench: the request named deb83a4e..62499f69, but the cleared emu/bench head is 195e9617
  (review 68). The reviewed range is `git log 62499f69 ^195e9617`: two commits, no merge. That
  includes the gap commit deb83a4e (the ADC1 conversion trace and the SPI1 byte event), which the
  request did not name.

On origin: tb/v1.1 = 21a84a9e, emu/bench = 62499f69.

## tb 21a84a9e (product side)

AddrTiming judges T-A1-30 and T-A1-35 ("applies the address only after RF is gone") on the
emulator. It compares the first sock.log WRITE with reg `source_ip` after the key against the
unkey, which is the time the bias channels reach 0 in hw.trace, plus t_rf_off on a guard-time build.

- What tb reads from sock.log is bench-interface only:
  - the names `source_ip`, `subnet` and `gateway`;
  - the address as "a.b.c.d";
  - t_us and the boot.
  No CH394 register offset reaches tb.
- BIAS_CHANNELS (2, 7, 8) and the pa_dac events are already in cleared tb (trace.py at ca344da8).
  Their basis is HIS 85, which is cleared.
- t_rf_off comes from the endpoint's build_prf3 (reviews 82 and 83): the emu-keys simulated value.
- Token scan: hits only on "bias" and test addresses (10.0.0.x). No new pin or register.

## emu/bench deb83a4e and 62499f69 (RE side, for the record)

- deb83a4e:
  - an opt-in ADC1 conversion trace, hw.trace `adc_conv` (G7250_ADC_TRACE=1, a probe run, never
    counted). Each event carries the channel and value plus the agent's RF-on state, key,
    bias_nonzero and chain_a_last;
  - an `spi_byte` event per SPI1 byte, for transfers with TSIZE 0.
- 62499f69:
  - the bench agent reads the key from the live port A level of PA10;
  - sock.log gets address WRITE entries. The model logs the write of the last byte of the
    gateway, subnet and source address at its own register offsets; the entries carry only the
    names;
  - `emulator.build_prf3` is read from BUILD.txt's line, or from G7250_BUILD_PRF3, and a
    mismatch stops the run;
  - a flash cut that tears nothing.
- The pin and register detail (PA10, PA11, chain A bit 7, SPI1, the ADC and SPI1 register writes in
  adc_conv_trace_check.py, the CH394 offsets, the flash addresses) stays in re/emu. It is the
  emulator's model of HIS 85 and HIS 40 and the MCU's public register map, and it is allowed on the
  RE side. PA10 and PA11 as chain A's output enable and latch are cleared HIS 85.
- The tb-facing interface (FIXTURES.md, PRODUCT-RUNNER.md: sock.log fields, emulator.build_prf3)
  gives tb names and values only. The adc_conv fields (chain_a_last, key) are in hw.trace only when
  a probe run opts in. tb does not read them; if it ever does, that needs a gate check first.

## Verdict

CLEARED, no findings. Cleared heads: tb 21a84a9e, emu/bench 62499f69.
