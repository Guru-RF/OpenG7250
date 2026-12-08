# HIS gate review 19 — clean-room check of product text (spec/draft, fw/v2-m3)

Asked by openg7250 on 2026-12-08. The question: does any of these ranges carry
a hardware fact beyond the cleared HIS at his/next 5c3fc6ce?

- **Range 1:** spec/draft `f64ac7e..e8c2d7c`, four commits, 77683fed to
  e8c2d7c1 (`spec/network-interface.md` B6.5, B11.7, T-B11-17;
  `spec/CHANGELOG.md`; `analysis/radio-day-checklist.md`).
- **Range 2:** fw/v2-m3 `3d6da99..c372db8`, one commit, c372db8a (the relay
  write: `main.rs`, `spi1.rs`, `safe.rs`, `keyseq.rs`, CHANGELOG, SAFETY).
- **Range 3:** the local fw/v2-m3 in g7250-fw-m3, `c372db8..f07161f`. That is
  0a543e3 and f07161f as asked, with the four commits between them and
  c372db8: 9608dc1, a88701a, 16b5b81, 1ce67e5. I read all six.

Every commit in the three ranges has the on8st noreply address as author and
committer.

## Range 1: spec/draft f64ac7e..e8c2d7c — CLEARED

- B6.5, B11.7 and T-B11-17 are host-protocol rules: one rate per DDC0 packet,
  the packet dropped at a rate change, the sequence number advanced by at
  least one. There is no hardware in them.
- The CH394Q UDP flow-control line is a context line, not added here.
- In the radio-day checklist:
  - The new row B7 reads the CH394 CHIPV in the product image's first run.
    This is HIS F2-Q2 (CHIPV at 0x0039, HIS 40 and HIS 90), and the value
    comes back to the RE side through the gate.
  - "The F1 test image stays minimal" refers to HIS 90.
  - "SEND only the passive probe of 1 MΩ or more" is a bench rule of protocol
    0.7 and 0127, not a HIS fact.
  - The rest is ctl command names and their status.
- There is no stock behaviour.

## Range 2: fw/v2-m3 3d6da99..c372db8 — CLEARED

| Statement | Source | Result |
| --- | --- | --- |
| chain A frame: the TX low-pass bit, bit 7 clear | HIS 85 "SPI1" | in HIS |
| one rising edge of PA11 latches; PA11 idle high | HIS 85 "Chain A frame, latch and idle level" (MEDIUM) | in HIS, tag carried by HIS |
| the byte and its latch pulse in one critical section, no other SPI1 transfer between | HIS 85 "For the product" (shared lines) | in HIS |
| PA10 untouched by the relay write | HIS 85 (PA10 chain A OE) | in HIS |

The chain A bits themselves are not in the code. A release holds none, and a
measurement build takes them from check 0.7 (0123), which is a radio
measurement. "1 µs at 64 MHz" is MCU timing. There is no stock behaviour.

Safety: a TX frame has bit 7 clear, and a key follows only a latched frame,
so a failed transfer or an unknown bit refuses the key. That fails closed.

## Range 3: g7250-fw-m3 c372db8..f07161f (local) — CLEARED

- **0a543e3** follows review 18's note. `SAFE_STATE` now starts with PB14
  low, then PA10 and PH10. The reset plan applies port B first, and the test
  `pa_dac_reset_first_then_the_output_enables_his_85_s1` holds it. This
  matches HIS 85 S1. The comment repeats HIS 85: no power-on reset, latches
  unknown until PB14 goes low.
- **a88701a, 16b5b81, f07161f** are drive-channel-only writes, the PA11 pulse
  only inside `spi1::shift_then`, and build checks against renamed imports
  and raw SPI2 writes. These are design guards. The facts they use (channel 1
  the drive; bias 2, 7, 8; SCK and MOSI shared by chain A, chain B and the
  ATU latches) are HIS 85.
- **1ce67e5** (m4-plan, fw-m2's review notes):
  - "No switch back to receive while RF is present" quotes HIS 85, line 263.
  - "PB14 floats high by the DAC's pull-up" is HIS 85 S1's known exposure.
  - The embassy TXC spin and IWDG are about the code and the MCU.
- **9608dc1** is a test only.

There is no stock behaviour in this range, and no new hardware fact.

**Range 1 (spec/draft f64ac7e..e8c2d7c): CLEARED.**
**Range 2 (fw/v2-m3 3d6da99..c372db8): CLEARED.**
**Range 3 (g7250-fw-m3 c372db8..f07161f, with 0a543e3 and f07161f): CLEARED.**
