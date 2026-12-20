# HIS gate review 183

- Range: emu/bench c950dd1e..535c02bd (one commit, no merges). c950dd1e is an ancestor of 535c02bd.
- Every changed file is under re/emu.
- Cleared HIS base: his/next 40d38eb1.
- Verdict: **CLEARED, one nit (N1).** Cleared emu/bench head 535c02bd.

## The commit

The ADC model's conversion time now comes from the image's own ADC clock and sampling time. Before, every conversion took a fixed 50 µs.

- **f_ADC.** ADC_CCR CKMODE 00 divides adc_ker_ck_input by PRESC (1 to 256). CKMODE 01, 10 and 11 divide adc_sclk by 1, 2 or 4. Either result is then divided by 2 for the analog block.
- **T_CONV.** T_CONV is T_SMPL plus T_SAR. T_SMPL comes from the channel's SMPx in SMPR1 or SMPR2: 1.5, 2.5, 8.5, 16.5, 32.5, 64.5, 387.5 or 810.5 cycles. T_SAR comes from CFGR RES: 8.5, 7.5, 6.5, 5.5 or 4.5 cycles for 16, 14, 12, 10 and 8 bits.
- **The kernel clock.** The clock model now gives adc_ker_ck_input:
  - RCC_D3CCIPR ADCSEL selects pll2_p_ck, pll3_r_ck or per_ck;
  - per_ck comes from RCC_D1CCIPR CKPERSEL: hsi_ker_ck, csi_ker_ck or hse_ck;
  - PLL2 P and PLL3 R are computed from PLLCKSELR DIVM2 and DIVM3, PLLxDIVR, the fractions, and PLLxON.
- **adc_sclk.** It is sys_ck, or sys_ck / 2 when HPRE is set.
- **Fallback.** With no clock known, the old fixed 50 µs stays, and the model logs it once.
- **Smoke.** adc_timing_check.py is added to m1_smoke as step [2zzd].

## Basis

### Public MCU facts (RM0468)

- The ADC clock schemes (CKMODE, PRESC, the divide by 2), T_SMPL and T_SAR come from §28.4.3, §28.4.13, §28.4.17 and table 228. The commit names these sections.
- The RCC kernel-clock selections and the PLL formulas come from RM0468's RCC chapter.
- The register addresses in the test, ADC1 at 0x40022000 and the common CCR at offset 0x308, are public map facts.
- The PLLxDIVR reset value 0x01010280 is the reference manual's reset value.
- HSI 64 MHz and CSI 4 MHz are public MCU facts, as review 21 found.

### The image's own settings

- The model reads the conversion time only from what the image writes to RCC and the ADC.
- Our product image sets ADCSEL = PER with per_ck = HSI (telemetry.rs at 3683aa56). So for our image, the time rests on HSI 64 MHz and its own PRESC, SMP and RES settings. These are all public facts or our own choices.
- No stock-firmware clock value is used. The test writes are synthetic values that exercise the documented fields. They are not taken from any image.

### What stays a model parameter

- hse_ck uses the model's existing `hseHz`, 25 MHz by default.
- CLOCKS-model.md already says this is "a model parameter for the stock regression only; the HSE of the board is not recorded, his/10" (D1).
- The new code reaches it only when an image selects per_ck = hse_ck, or a PLL fed by HSE. Our product image does neither.

### Not modelled, and stated so

BOOST, the datasheet's ADC clock limit and the delay between conversions are not modelled, and ADC-model.md says so.

## N1 (nit)

- ADC-model.md names hse_ck as a per_ck source without the caveat CLOCKS-model.md gives.
- Suggest one clause: "with hse_ck (or a PLL from HSE) the time rests on the model parameter hseHz, not a board fact (D1)".
- This is not blocking.

## Product side

Nothing reaches the product side. The model only changes virtual time: the image sees an earlier EOC, and no new fixture or interface appears.

## Scans

- The token scan of `git diff c950dd1e 535c02bd` gives 87 lines, all in re/emu: ADC or adc, RCC, MHz, the RM0468 register names and addresses above, and synthetic test values. The 0x5FFF0100 in the test is a Renode test placement of the clock model, not a device address.
- The commit-message scan hits ADC, RCC and MHz, the same terms.
- No crystal value appears as a board fact, and there is no stock value and no local path.

## Safety (0023, 0025)

- This is the emulator only.
- The model now gives the conversion time the image's own settings imply, so emu's tick_limits timing is closer to the radio's.
- The emulator stays a lower bound for the radio, as review 171's O1 said.

## Addendum: N1 fix, emu/bench 535c02bd..ce32e88e

- Range: one commit, no merges, docs only. It changes only re/emu/docs/ADC-model.md. 535c02bd is an ancestor of ce32e88e.
- The added text: "With hse_ck, or a PLL fed by HSE, the conversion time rests on the clock model's parameter hseHz (25 MHz by default), not a board fact (the HSE of the board is not recorded, his/10; docs/CLOCKS-model.md)".
- This is the clause N1 asked for, and it matches CLOCKS-model.md and D1.
- The token scan hits only the added lines' ADC, HSE and MHz wording, which states the caveat itself.
- Verdict: **N1 CLOSED.** Cleared emu/bench head ce32e88e.
