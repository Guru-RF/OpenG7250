# HIS gate review 22 — clean-room check of fw/v2-m3, fw/v2-m4 and fw/v2-m1 since review 19

Asked by openg7250 on 2026-12-08. The question: does any range carry a
hardware fact beyond the cleared HIS at his/next 0fee9341, or any stock
behaviour? Verdict per range.

- **Range 1:** fw/v2-m3 `c372db8..5757ae2`, merged into fw/v2-m1 3f4508ed.
- **Range 2:** fw/v2-m4 `676c473..15249aa2`, merged into fw/v2-m1 3f4508ed.
- **Range 3:** fw/v2-m1 `aba9a60..7852fbc4`, one commit.

Some commits were already gated, and I did not read them again:
- review 18: fw/v2-m4 up to 676c473, and fw/v2-m3 up to 3d6da99;
- review 19: fw/v2-m3 c372db8..f07161f (9608dc1, a88701a, 16b5b81, 1ce67e5,
  0a543e3, f07161f).

The two ranges share most of what is left, through the merges beac2fbe and
cb6859c6. I read every non-merge commit in `5757ae2 15249aa2 ^f07161f
^676c473`, 29 commits.

Range 1 also brings in, through the merge, eight fw/v2-m4 commits from
before review 18's base d9e4397: d9e43975, 2a744a2e, 49efd727, d49db046,
f312e147, b974fe96, b547ee0c and a93194ab. They are tests of the T-A3 and
T-B11 rows. I read them as well, as the diff `a93194ab~1..d9e4397`.

Every commit has the on8st noreply address as author and committer.

Method:
- I read the diffs, kept in `.work/clean-room/r22/`.
- I scanned every added line for pins, hex values, times, rates, physical
  values and claims about FPGA, CH394 or relay behaviour (`hwgrep.py`,
  `numgrep.py`).
- I traced each hit to HIS 0fee9341, the spec, an MCU manual or a test
  fixture.

## What the new code states, and where it comes from

| Statement | Source | Result |
| --- | --- | --- |
| DRDY ~48 kHz at every rate; times from DRDY's rising edge | HIS 80 (MEDIUM, unmeasured) | in HIS, tag carried ("absolute rate not measured") |
| a late read may return the newest block, an older one or a torn mix; no flag is assumed; firmware counts its own late services | HIS 80 F4-Q6 (review 20) | in HIS, and it follows W1 of review 20 |
| late limit 1.5 periods; DRDY tolerance +10 %; jitter bound 5 629 ns; loss queue | firmware design on the HIS rate, stated as assumptions until T-B6-28 measures them | ours |
| 0x01: a 24-byte frame, byte 0 the status byte, the only byte a transmit bit may sit in; NCO words; the rate index | HIS 80 | in HIS |
| the FPGA's transmit-enable bits | `keyseq::FACTS` `bits: None`, so `tx_enable` refuses (BitsUnknown) | not claimed |
| 0x04: two big-endian 24-bit values a sample | HIS 80 F4-Q4 | in HIS |
| no switch back to receive while RF is present; the drive goes first | HIS 85, line 263 | in HIS |
| PA10 high disables chain A; PA11 left untouched; latch pulse only on PA11 | HIS 85 (HIGH, MEDIUM) | in HIS |
| SPI2 at 4 MHz (HSI 64 MHz / 16), within the 6.1 MHz board-link bound; mode 0, MSB first, LD low idle | HIS 85 (review 17 C1, T1) | in HIS |
| SPI1 at 1 MHz; TXC; MODF, TIFRE, CRCE; PRIMASK and BASEPRI | RM0468 and the vendored embassy driver | MCU facts |
| `t_rf_off`, `t_settle`, `P_rf_off`, `t_reset_wait`, P-RF-3's decay bound | spec (0116, 7421728), our parameters, measured on the radio | not stock |
| High Priority status at 50 ms from the due time (7852fbc4) | spec T-B9-01 | host protocol |

Test fixtures, not facts:
- `rx_frame` `entry(2, 0xA4, ...)` sets bytes 1 to 10. The earlier fixture
  had 0xA5. 0xA4 appears nowhere on the RE side or in HIS.
- `relays::Timing` uses 10 ms and 20 ms and 500 mW.
- The P-PWR-2 values 11.73–15.87 V and 10.5 V are 13.8 V ± 15 %, a fixture
  since 006d89f6 (2026-11-30).
- The DRDY times in the `DrdyWatch` tests are fixtures too.

Nit N1, no change needed: rx.rs, at `key_frame`, says "after a failed RF off
it still holds the transmit bits, as the FPGA does". This is not a claim
about FPGA behaviour: the write did not reach the FPGA, so the last frame
written must be assumed in force. "As the FPGA must be assumed to" says
that, and does not read as a known behaviour.

No range has a stock sequence, timing, register value or data format. The
key and unkey orders come from A3.9a and the HIS 85 constraints, not from
stock.

Safety, seen while reading and not asked:
- The PA DAC and SPI1 transfers now run with interrupts enabled.
- The pin configuration is in a short critical section.
- TXC is bounded.
- A failed drive write while keyed raises INTERNAL_ERROR.
- RF off that does not reach the FPGA keeps the builder's transmit bits, and
  the run waits.

All of these fail closed. The HIS 85 rule "no switch back to receive under
RF" is kept: nothing moves back until RF is gone, by `t_rf_off` or by
`P_rf_off`.

## Verdict

- **Range 1 (fw/v2-m3 c372db8..5757ae2, with the eight m4 commits merged in): CLEARED.**
- **Range 2 (fw/v2-m4 676c473..15249aa2): CLEARED.**
- **Range 3 (fw/v2-m1 aba9a60..7852fbc4): CLEARED.**
