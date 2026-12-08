# HIS gate review 18 — clean-room check of product diffs (fw/v2-m4, fw/v2-m3)

Asked by openg7250 on 2026-12-08. The question: does either range carry a
hardware fact beyond the cleared HIS at his/next 5c3fc6ce?

- **Range 1:** fw/v2-m4 `d9e4397..676c473`, one commit, 676c473b
  (`crates/radio/src/ddc.rs`, `crates/radio/tests/ddc0_path.rs`).
- **Range 2:** fw/v2-m3 `c67d856..3d6da99`, seven commits, 918e5ce4 to
  3d6da998. The commits touch `board/app/src/{main,pa_dac,spi1,rf_path}.rs`,
  `crates/layout/tests/forbidden.rs`,
  `crates/safety/src/{keypath,keyseq}.rs` with the tests of keypath, and
  CHANGELOG, SAFETY, m4-plan and tx-lock-audit.

Every commit in both ranges has the on8st noreply address as author and
committer.

## Range 1: fw/v2-m4 d9e4397..676c473 — CLEARED

The commit is the B11.7 loss handling: a gap queue in the sample ring, a
dropped packet, and a sequence-number skip. Its hardware statements:

| Statement | Source | Result |
| --- | --- | --- |
| DRDY marks a sample batch; samples are 24-bit | HIS 80 (DRDY PE10; 0x04 RX I/Q read, two signed 24-bit values per sample) | in HIS |
| 4 samples per DRDY at 192 kS/s | HIS 80 (8/4/2/1 per DRDY for rate index 0–3; 384/192/96/48 kS/s) | in HIS |
| High Priority status byte 30 bit 0 | the host protocol (openHPSDR P2, spec B11.7), not hardware | not a HIS matter |

The rest (ring size, DTCM, tick timing, the gap queue) is product design.
There is no stock behaviour, no register value and no timing taken from the
factory image.

## Range 2: fw/v2-m3 c67d856..3d6da99 — CLEARED

| Statement (where) | Source | Result |
| --- | --- | --- |
| SPI2 SCK PB13, MOSI PB15, transmit-only, mode 0; LD PB12; RESET PB14 (pa_dac.rs, main.rs, forbidden.rs) | HIS 85 "SPI2" | in HIS |
| LD idle low, one high pulse after each two-byte word (pa_dac.rs) | HIS 85 "LD on the radio"; idle low also follows from the datasheet (LD high makes the latch transparent) | in HIS |
| Word: two 0 bits, address LSB first, data 9..0; channels 1–8 only; 9, 10 test outputs MUST NOT be selected; codes up to 1023 (keyseq.rs `pa_dac_word`) | HIS 85 "Word for the product" (PROBABLE with the REVERSE strap) and "Word" | in HIS; the doc comment carries the PROBABLE |
| SCK at most about 6.1 MHz on this link, 1 MHz used (pa_dac.rs) | HIS 85 "SCK bound" (MEDIUM) | in HIS, well inside |
| LD raised after TXC, high ≥ 50 ns, low ≥ 50 ns before the next word (pa_dac.rs) | HIS 85 "LD on the radio", product rule (datasheet tLDH, tLDC, tCHL) | in HIS |
| PB14 low: every output at VrefL (main.rs, keyseq.rs, tx-lock-audit) | HIS 85 safe-state table, "RESET" | in HIS |
| Channel 1 the drive; bias channels 2, 7, 8 (keyseq.rs) | HIS 85 channel map | in HIS |
| SPI1 SCK PG11, MOSI PD7, AF5, mode 0, MSB first, 8-bit; shared by chain A (PA11), chain B (PH12), ATU latches (PD13, PG2, PG5) (spi1.rs, forbidden.rs) | HIS 85 "SPI1" | in HIS |
| Chain A bits 0–6 one TX low-pass filter each, bit 7 the T/R bit (keyseq.rs `chain_a_frame`) | HIS 85 "SPI1" | in HIS |
| SPI1, SPI2, SPI3 share one kernel clock; per_ck = HSI 64 MHz (main.rs, pa_dac.rs) | STM32H7 reference manual (MCU, public) | not a board fact |
| GPIO block range 0x5802_0000–0x5802_2BFF (tx-lock-audit, context line) | STM32H7 memory map (MCU, public); not added by this range | not a board fact |

These are product design, not hardware facts:
- the write order: the drive at the RF step before RF, 0 first at RF off;
- the TX state's chain A frame;
- keeping chain A disabled in receive;
- the 1 MHz SPI1 clock;
- the LD margin of 16 cycles.

There is no stock behaviour: no stock register value, sequence, timing or
code range. The deleted 300–1000 range does not come back.

Safety (0023, 0025):
- pa_dac.rs never names PB14. The module writes only after a key sequence's
  RF step has released PB14, and a failed write goes back to the safe state.
- `DriveWriter::at_unkey` writes nothing in a build that never reaches an RF
  step.
- Nothing in either range writes from the CTRL side, and nothing touches the
  install path.

## Note outside the ranges, for fw-m3 (not a finding against them)

HIS 85 at 5c3fc6ce (review 17, S1) makes PB14 low **the first RF-section
step, before any other RF-section pin**. The product's safe state at 3d6da99
drives PB14 third: `crates/safety/src/safe_state.rs`
`output_enables_before_anything_else` pins `SAFE_STATE[0..3]` as PA10, PH10,
PB14. The order is older than both ranges. The gap is a few GPIO writes, and
the real exposure is the power-on window that HIS 85 already names. Still,
the product order and that test should follow the cleared HIS: PB14 first,
then PA10 and PH10. Otherwise fw-m3 should record why not.

**Range 1 (fw/v2-m4 d9e4397..676c473): CLEARED.**
**Range 2 (fw/v2-m3 c67d856..3d6da99): CLEARED**, with the note above for
fw-m3.
