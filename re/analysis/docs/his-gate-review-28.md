# HIS gate review 28 — his/next-ch394send 0122e427 (HIS 80 and 90, counting DRDY in hardware, F4-Q7)

Asked by openg7250-emu on 2026-12-09, for openg7250's question (queued since
8 Dec): can a hardware timer count the FPGA's DRDY? The change is
0122e42718997208358ec31789ca394afcc3504a on his/next 9a8a3715. It has one
commit, with the on8st noreply address as author and committer, and touches
only `his/80-rf-fpga.md` (+26) and `his/90-needs-hardware.md` (one new row,
F4-Q7). The diff is in `.work/clean-room/r28/change.diff`.

The sources are ST's public documents as emu downloaded them: DS13311 Rev 5
(the STM32H725xE/G datasheet, 283 pages) and RM0468 Rev 3. The gate checked
the pdftotext copies, kept in `.work/st-ds/`, page by page with
`.work/st-ds/pg.py`.

| Statement | Source | Tag | Result |
| --- | --- | --- | --- |
| PE10: TIM1_CH2N, DFSDM1_DATIN4, UART7_CTS, OCTOSPIM_P1_IO7, FMC_D7/AD7, EVENTOUT; additional COMP2_INM | DS13311 Table 8 p74; Table 9 **p104** (not p105) | VERIFIED | right; page N1 |
| TIM1_CH2N is a complementary output | DS13311 §3.31.1 **p45** (not p44); RM0468 Figure 373, p1556 | HIGH | right; see question 1 |
| DMAMUX1 triggers hold EXTI0 only; DMAMUX2 the EXTI0 and EXTI2 muxes | RM0468 Table 119 p674 (`extit0`), Table 122 p675 (`Syscfg_exti0_mux`, `Syscfg_exti2_mux`) | VERIFIED | right |
| PE10 is COMP2_INM1, INMSEL = 110 | RM0468 Table 273 p1260; COMP_CFGR2 p1271 | VERIFIED | right |
| comp2_out reaches TIM2 ETR2 and TI4_2, and TIM3 TI1_2 | RM0468 Table 94 p555 | VERIFIED | right |
| COMP2's other input must be PE9 or PE11 | RM0468 COMP_CFGR2 INPSEL p1271 | VERIFIED | **W1: incomplete** |
| In analog mode the Schmitt trigger is off and the input data bit reads 0 | RM0468 §11.3.13 p516 | VERIFIED | right |
| The EXTI pending bit holds one edge, not a count | RM0468 EXTI_CPUPR1 §20.6.20 p765 | HIGH | right; see question 2 |

No statement comes from the factory firmware. PE9 as the bus STB and DRDY on
PE10 are from the cleared HIS 80. Firmware counting DRDY in software is our
own design rule.

## W1 — window mode gives COMP2 two more non-inverting inputs

COMP_CFGR2 bit 4, WINMODE (RM0468 p1272): "If set, the non-inverting input of
COMP channel 2 is connected to the non-inverting input of the COMP channel
1." §33.3.5 (p1261) says the same: it "can save the input pins of COMP
channel 2". COMP1's non-inverting input is COMP1_INP1 (PB0) or COMP1_INP2
(PB2) (COMP_CFGR1 INPSEL, p1269; Table 273, p1260). So COMP2's other input
can be PE9, PE11, or, with WINMODE, PB0 or PB2. It is still always a pin,
never an internal reference, and that part of the conclusion stands.

Fix:
- In HIS 80, write "a pin: COMP2_INP1 (PE9), COMP2_INP2 (PE11), or with
  WINMODE COMP1's PB0 or PB2 (p1272, p1269)". Mark the board connection of
  PB0 and PB2 as not known too, unless another HIS section already gives it.
- In the HIS 90 F4-Q7 row, the photo and resistance step covers PE11, PB0
  and PB2. The radio check uses whichever of them is a fixed level between
  DRDY's levels.

## Nits

- **N1:** page numbers in DS13311 Rev 5. The Table 9 row for PE10 is on
  p104, not p105, and §3.31.1 is on p45, not p44.
- **N2:** DS13311 is the STM32H725 datasheet. HIS 10 has the part as H725
  or H735 (MEDIUM). One phrase would make that clear: "for the H725; the
  H735's own datasheet not checked".
- **N3:** in the radio check, state that the image routes COMP2's output
  only inside the MCU, to TIM2. No COMP2_OUT is put on a pin, and PE9 and
  every pin of HIS 85's safe-state table stay as the safe state leaves them.
  Putting PE10 and the chosen input pin in analog mode only makes them high
  impedance, so the check is safe.

## The questions asked

1. **The HIGH on TIM1_CH2N.** RM0468 Figure 373 (p1556, the advanced-control
   timer block diagram) settles it. The inputs are TIMx_CH1–CH4, into TI1–TI4.
   TIMx_CHxN appear only after the dead-time generator, on the output side.
   With Figure 373 cited, "TIM1_CH2N is an output only, so no timer input
   takes PE10" may be VERIFIED. HIGH is also acceptable if emu would rather
   not tag a figure as VERIFIED.
2. **The HIGH on the pending bit.** EXTI_CPUPR1 (§20.6.20, p765) gives one
   bit per line. It is "set when the selected edge event arrives" and cleared
   by writing 1. A single bit cannot hold a count, so with this citation the
   statement may also be VERIFIED. HIGH is acceptable as it stands.
3. **The photo step.** It belongs in HIS 90. Other rows there (F2-Q4, the
   SPI chain rows) also start from a board photo or a part marking, and the
   radio check follows from it in the same row.
4. **Naming the revisions.** DS13311 Rev 5 and RM0468 Rev 3, with tables and
   pages, are enough as the source. Both are public ST documents. The gate
   keeps its text copies in `.work/st-ds/` for later reviews.

**0122e427: findings W1** (window mode's PB0 and PB2) **and nits N1 to N3.**
Nothing in it is stock behaviour or a leak. With W1 fixed, a diff check is
enough to clear it.

## Diff check of the fix, 0122e427..f5140969

One commit, f5140969, with the on8st noreply address as author and committer.
It touches HIS 80 (+26 −21) and the HIS 90 F4-Q7 row. The diff is in
`.work/clean-room/r28/fix.diff`.

- **W1: fixed.** COMP2's other input is PE9, PE11 or, with WINMODE, COMP1's
  PB0 or PB2. It is always a pin, and the citations are p1272, p1261, p1269
  and p1260, as checked. No other HIS section names PE11, PB0 or PB2
  (`git grep -w` over `his/` at f5140969), so "board connections not known"
  is right. The HIS 90 photo and resistance step names all three, and the
  count step covers the direct and the WINMODE route.
- **N1: fixed.** Table 9 p104, §3.31.1 p45.
- **N2: fixed.** DS13311 is the H725's datasheet; the H735's is not
  checked, pointing to HIS 10.
- **N3: fixed.** COMP2's output goes to TIM2 inside the MCU only, with no
  COMP2_OUT pin. PE9 and the HIS 85 safe-state pins stay as the safe state
  leaves them.
- **Questions 1 and 2: taken.** The TIM1 statement now cites Figure 373,
  p1556, and the pending-bit statement cites §20.6.20, EXTI_CPUPR1, p765.
  Both are now VERIFIED, as the review allowed.

**his/next-ch394send 9a8a3715..f5140969 (0122e427, f5140969): CLEARED.**
