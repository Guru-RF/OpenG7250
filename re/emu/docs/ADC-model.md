# ADC model (Main ADC1)

`models/csharp/G7250Adc.cs` with `platforms/g7250_main_adc.repl`. It replaces
Renode 1.17's `STM32H7_ADC` (`adcM1S2`), whose raw values were wrong (DR read 2
for a set input voltage). Step 1c of `docs/PRODUCT-TESTBENCH-PLAN.md`.

Loaded by `product_run.py` (bench and product runs) and, since step 2, by
`m1_run.py` for every stock Main run: the PA plant drives its analog inputs
(`docs/PA-plant-model.md`).

Sources: ST RM0468 (public), ADC chapter, DMAMUX1 request table (adc1_dma = 9)
and interrupt table (ADC1_2 = 18). Channel numbers are the datasheet's INPx
inputs; the board pins per channel are in `his/85-rf-control.md` ("ADC1
metering inputs").

## What it models

- ADC1 registers ISR, IER, CR, CFGR, CFGR2, SMPR1/2, PCSEL, LTR/HTR, SQR1–4,
  DR and the rest as plain storage; ADC2 registers are stored but do not
  convert; the common registers CSR, CCR and CDR at +0x300.
- Power-up: DEEPPWD (set after reset), ADVREGEN with LDORDY, ADCAL completes
  at once, ADEN with ADRDY, ADDIS, ADSTART, ADSTP.
- Regular sequence of up to 16 ranks, single and continuous mode; one
  conversion per 1 / `conversionRate` of virtual time (default 20 kHz).
- Resolution 16, 14, 12, 10 and 8 bit, both RES encodings of RM0468.
- raw = round(V / Vref × (2^bits − 1)), clamped; Vref 3.3 V by default. Input
  voltages per channel come from `SetChannelVoltage(channel, volts)` (harness,
  test-bench fixture or a plant model); unset channels read 0 V.
- A raw result per channel, `SetChannelRaw(channel, value)` (the bench's
  `sensor.raw`, 2026-11-30): the next conversions of that channel give the value
  as given, not scaled and not clamped, ahead of the voltage, until
  `SetChannelRaw(channel, -1)`, `ClearChannelRaws()` or a reset.
- A keyed raw result, `SetChannelRawKeyed(channel, value)` (the bench's `sensor.set`
  with while_keyed, 2026-12-01): the value while the RF-on probe (`SetRfOnProbe`,
  registered by the bench agent) says RF is on, else 0; without a probe 0. Setting
  either form clears the other.
- A held keyed raw result, `SetChannelRawKeyedHold(channel, value)` (sensor.set with
  while_keyed and follow_drive false, 2026-12-15): the value while the RF-held probe
  (`SetRfHeldProbe`: key and bias on, the drive not looked at) says so, else 0;
  without a probe 0. Setting any form clears the others.
- Conversion trace (2026-12-13): with G7250_ADC_TRACE=1 in the environment, each
  conversion (channel, SQ1 at ADSTART, rank, result, whether it reached DR, keyed-only)
  is handed to the bench agent with its RF-on state (`RfState`) as a hw.trace event
  `adc_conv`; at most 20000 per reset (`ConvTraced`, `LastConvEvent`). Off by default.
- EOC, EOSMP, EOS; OVR when DR is not read before the next result without DMA
  (OVRMOD selects keep or overwrite); a DR read clears EOC. Interrupt line from
  IER.
- DMA: a request edge per conversion with DMNGT one-shot (01) or circular (11).

## Conversion time (2026-12-20)

Each conversion takes T_CONV / f_ADC of virtual time, from the image's own setting, as RM0468 (sections 28.4.3,
28.4.13, 28.4.17, table 228) gives it:

- the ADC input clock: ADC_CCR CKMODE (bits 17:16) 00: adc_ker_ck_input divided by PRESC (ADC_CCR bits 21:18: 1, 2,
  4, 6, 8, 10, 12, 16, 32, 64, 128, 256); 01, 10, 11: adc_sclk divided by 1, 2 or 4. adc_ker_ck_input comes from the
  clock model (RCC_D3CCIPR ADCSEL: pll2_p_ck, pll3_r_ck or per_ck, RCC_D1CCIPR CKPERSEL: hsi_ker_ck, csi_ker_ck or
  hse_ck), adc_sclk is sys_ck when HPRE is 0, else sys_ck / 2. With hse_ck, or a PLL fed by HSE, the conversion time
  rests on the clock model's parameter hseHz (25 MHz by default), not a board fact (the HSE of the board is not
  recorded, his/10; docs/CLOCKS-model.md);
- f_ADC, the analog block's clock: that input clock divided by 2 (both schemes);
- T_CONV = T_SMPL + T_SAR in f_ADC cycles: T_SMPL from the channel's SMPx (SMPR1 channels 0 to 9, SMPR2 10 to 19,
  3 bits each): 1.5, 2.5, 8.5, 16.5, 32.5, 64.5, 387.5 or 810.5 cycles; T_SAR by CFGR RES: 8.5 (16 bit), 7.5
  (14), 6.5 (12), 5.5 (10), 4.5 (8).

With no ADC clock known (the chosen PLL off or unset, a reserved PRESC), a conversion takes 1 / conversionRate (50 us
at the platform's 20000 a second, the timing before 2026-12-20) and the model logs that once. Before this change every
conversion took 50 us, so a five-channel read took 250 us where the radio takes a few microseconds per channel.

## Not modelled (documented assumptions)

BOOST and the datasheet's ADC clock limit (an over-fast clock converts at that speed), the delay between
conversions, external triggers (a sequence started with EXTEN ≠ 0 runs at the same
timing and logs "not modelled: ADC1/CFGR EXTEN" once), injected conversions,
oversampling, offsets, analog watchdogs, differential inputs, dual mode, ADC2
conversions, calibration values, left alignment, ADC3.

## Self-test

`firmware-tests/bench/adc_test.c`, with the bench inputs INP1 = 0.5 V,
INP4 = 1.65 V, INP5 = 3.3 V: LDORDY, calibration, ADRDY; a software-read
12-bit sequence (620 and 2048); EOS and the end of a single sequence; 16-bit
full scale (0xFFFF); continuous conversions into a circular DMA ring; ADSTP and
ADDIS. 11 of 11 pass.
