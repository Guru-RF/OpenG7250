# HIS gate review 132: emu/bench 09340a16..0c3fff91

Date: 2026-12-15. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The range starts at the cleared head emu/bench 09340a16 (review 113), so there is no gap. It is
three commits with no merge, all by on8st, and the start is an ancestor of the end. All 13 files are
under re/emu (+749 -22). On origin, emu/bench = 0c3fff91.

### The commits

- **93d2fb61, G7250_CH394_SOCK_DIAG.** A socket and EXTI10 diagnostic for fw-m4's DDC0 stall. It
  logs the image's Sn_CR, Sn_IR and TX_WR writes and reads, SENDs, EXTI CPU mask register 1 bit 10,
  PC samples and a watched address range. It is off by default and never used in a counted run.
  Checked by sock_diag_check, step [2zy] of m1_smoke. These are RE-side diagnostics in re/emu.
- **5fe3836b, sensor.set while_keyed and cw.log.**
  - while_keyed now reads only while RF is commanded: key.log's key is 1, a bias output is above
    0, the drive is above 0, and the RF-off word has not been read since the key latched.
  - cw.log logs each store of fw-m3's CW element word with its radio time. Entries are {t_us,
    mark, n, fw_us, resets}. Checked by rf_on_check and cw_log_check.
- **0c3fff91, duc.feed.** The emulator makes a DUC0 feed on its own radio clock, for T-A3-72.
  - It takes from_port, rate_ksps (48, 96, 192 or 384), amp, tone_hz and seq_start, and runs until
    stop.
  - Its packet is tb 2b43eeea's: a 4-byte sequence, then 240 samples of I then Q, each 24-bit.
  - It appears in net.log as injected.

openg7250 reports smokes p26 to p28 ALL PASS.

## openg7250's question: do the cw.log and duc.feed docs name an address?

No. The bench-interface entries in re/emu/docs/FIXTURES.md (cw.log, duc.feed, and the while_keyed
change) name no address, offset or register:

- cw.log refers to "the emu-keys build's CW element word" and points to PRODUCT-RUNNER's "Emulator
  identity" section.
- while_keyed says "the RF-off word".
- duc.feed describes the P2 packet only.

A grep of the FIXTURES diff for 0x, 5802, PWR, offset, Sn_, EXTI, SPI and register finds nothing.

The address 0x58024BF4 (PWR offset 0x3F4) appears only in re/emu/docs/PRODUCT-RUNNER.md and the C#
models. That is RE-side emulator text, as with SIPR in review 109 and the identity and RF-off
words before it. tb/v1.1 on origin has no match for the address in any spelling.

## Checks

- Every file is under re/emu. Emulator behaviour stays out of the HIS.
- The CW word's layout in PRODUCT-RUNNER matches fw 685de7c1 (review 127).
- No HIS statement is added or changed.

## Verdict

CLEARED, no findings. The cleared head is now emu/bench 0c3fff91. No findings are open. The watch
item stands: tb uses cw.log and duc.feed by name, never by address.
