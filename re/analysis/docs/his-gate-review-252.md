# HIS gate review 252: spec/draft 7958c472..7d95a4a9 (0149 proposed)

Requested by openg7250 on 2026-12-22. One commit, 7d95a4a9, pushed. It adds decision 0149 (the
core clock for r1.0) as proposed, not accepted, for ON8ST.

## Range checks
- 7958c472 (the cleared spec head, review 251) is an ancestor of 7d95a4a9. The range has one
  commit and no merges. origin/spec/draft is 7d95a4a9. Author and committer are on8st.
- Four files changed, 172 lines in: decisions/0149-the-core-clock-for-r1-0.md (new, 162
  lines), CHANGELOG.md, traceability-auto.md and analysis/r1.0-pr-checklist.md. No spec text,
  register map or test row changes; it is a proposal only.
- Saved for the record: .work/clean-room/r252/spec.diff, msgs.txt and 0149.md.

## HIS citations (as openg7250 asked me to check)

| 0149 says | his/next d59fc16f says | Check |
|---|---|---|
| Supply: SMPS feeding the LDO at 2.5 V (HIS 10, MEDIUM) | HIS 10 "Core supply": the RM0468 configuration "SMPS supplies the LDO, SMPS output 2.5 V also available ..." (MEDIUM) | right, tag kept |
| The HSE frequency is not in the HIS (F1-Q2, D1), so no clock can come from it | HIS 10 "HSE": not recorded until read from the board (D1) | right; (b) uses the HSI only |
| The clock the vendor bootloader leaves at entry is not known (F1-Q4) | HIS 10 "State at application start (F1-Q4, open)": not known, radio only | right |
| The CH394's board bound of about 17 MHz (HIS 40, MEDIUM) | HIS 40: about 17 MHz, the upper value seen in use on the board link (MEDIUM) | right |
| DRDY at 48 kHz (HIS 80, MEDIUM, unmeasured) | HIS 80: about 48 kHz (MEDIUM; absolute rate unmeasured) | right; the 10 % tolerance is fw's own allowance, said as such |
| The FPGA bus's set-up, strobe and turnaround times are not known (HIS 80 F4-Q1) | HIS 80 "Bus cycle": not known, they need a measurement | right |

## Nothing claimed from RM0468 or DS13311
- 0149 says RM0468 is "not read" and DS13311 "relayed, not read" on the product side.
- Option (b)'s PLL example (DIVM1 8, DIVN1 32, DIVP1 2) is given as fw-m4's example, and says
  that "RM0468's PLL input and VCO ranges must be cited before these values are used".
- The wait states, PLL ranges, maxima per voltage scale and supply current are each listed as
  to be read and cited before (b).
- The flash's 3 wait states and WRHIGHFREQ 2 are the boot stage's own setting today, not a
  claimed table.
- No value is taken from either document.

## (a1) and (a2) against A3.10, B6.7 and T-B6-09
- **(a2):** a refused 192 request gets reason 3, "sample rate not offered" (Table B8-3,
  B6.7), with ddc_rates 0x03. That matches, and it keeps T-B6-09's "each offered rate streams
  without loss".
- **(a1):** 192 stays offered, and T-B6-09 would then judge 48 and 96 only. 0149 lists that
  change under Cost and Consequences, so T-B6-09's "without loss for each offered rate" has to
  change with it. It does say so.
- **The losses under (a1)** are A3.10's DL1 sheds, unintended losses of B11.7, shown with byte
  30 bit 0. See N1 for the counter.

## The four checks
- **Traceability:** every HIS citation is as cleared and tagged. No stock fact: the vendor
  bootloader's entry state is cited only as not known.
- **Tags:** HIS 10's, HIS 40's and HIS 80's MEDIUM are carried.
- **Indirect leaks:** none. D1 is respected: no HSE frequency, and (b) avoids the HSE.
- **Safety under 0023 and 0025:** a proposal only. 0149 keeps the boot stage at 64 MHz, so the
  safe state's 18.3 us against A3.6's 20 us stands, and fw's standing order of no clock code
  without ON8ST's word stands.

## Scans
- **Token scan of the added lines:** MHz, kHz, HIS 10, HIS 40, HIS 80, CH394, SPI6, SPI2, ADC,
  DAC, GPIO, TIM6, TIM7 and latch. All are cleared names or the proposal's own clock figures.
- **Commit-message scan:** MHz.

## Note (not a finding)
- **N1:** (a) says DDC0 losses at 192 ksps show "with byte 30 bit [0] and in `rx_lost`".
  - In fw 69daadda (review 238), DL1's shed edges are counted by the stream's grid as late
    services: rx.rs late_services(), which is Table M-6 rx_late (decision 0130), with byte 30
    bit 0.
  - Before ON8ST decides, spec should name the counter the firmware actually raises, or say
    that fw changes it. T-B6-09's judging under (a1) depends on it.

## Verdict
CLEARED, no findings, as a proposal. The cleared spec head is now 7d95a4a9. N1 goes to spec
before ON8ST's decision.
