# Questions for the HIS: transmit path (2026-11-30)

> **Update 2026-12-05:** ON8ST accepted every proposed decision 0084–0115 as the answer sheet
> recommends (spec/draft bc0335a; (a) throughout, except 0094 (b), 0113 (c), 0114 (b), 0115 (a)),
> and the 14 emulator tests are numbered (T-A3-E01..E09 → T-A3-69..77, T-B10-E01..E05 →
> T-B10-49..53). Where this file calls those decisions or tests "proposed", they are now accepted
> and in force; the proposed Annex P encodings are in Table P-1.

- Status: analysis, 2026-11-30. Hardware questions that the spec cannot answer (AGENTS.md rule 7).
  The openg7250 session routes them to the RE side; this session does not look for the answers.
- Source: `analysis/m4-transmit-m3-safety-open-points.md`, "For the HIS, not for a decision".
  The spec context is cited for each question. Hardware facts appear only as the spec already
  cites them from [HIS].
- Answers are wanted as HIS facts with a confidence tag. Each answer feeds a proposed decision
  or an Annex P value, named in each question.

## Questions

1. **The key sequence at pin level.** Which of the lines of Table A3-6b (PF4, PF6, PC7, PH11,
   PA10, PB14, PA bias DAC channels 2, 7, 8), and which other lines, must change to put RF on
   the antenna port, and in which order? Does the FPGA need a transmit enable, and if so, is it
   in the 0x01 configuration frame ([HIS] HIS 80 says the frame "may hold" one) or elsewhere?
   Is the third tuning word the transmit word (P-TX-1, HYPOTHESIS)?
   - Spec context: A3.9a item 4 fixes only the order T/R and RX attenuator, settle, SEND, RF
     delay, RF; A3.6 and Table A3-6b give the safe levels.
   - Feeds: 0088 (what the arm opens), P-TX-1, P-RX-2; HIS-02, HIS-07, HIS-10, HIS-12.

2. **Bias settle time.** After DAC channels 2, 7 and 8 are written with the transmit bias
   (P-PWR-5), how long until the PA bias is stable enough for RF? Does releasing PB14 (PA DAC
   reset) add to it?
   - Spec context: under 0088 (a) the bias settle time joins the key latency, which must keep
     `t_rf_off` + `t_settle` ≤ 98.75 ms (B10.5).
   - Feeds: 0088 (a) or (b); P-PWR-5, P-RF-2; HIS-12.

3. **Chain A output enable at every key.** May SPI1 chain A's output enable (PA10) be toggled
   at every key and unkey, or must it stay enabled while any TX low-pass filter is selected?
   For example, does disabling it drop the filter relays, or the T/R bit 7 that the spec cites?
   - Spec context: Table A3-6b row PA10 ("SPI1 chain A output enable (TX low-pass bank, T/R bit
     7)"); A3.1b (the filter may follow the TX frequency while unkeyed if it is not in the receive
     path).
   - Feeds: 0088; P-RF-1; HIS-07.

4. **Drive mapping per band.** Does the mapping from the drive level (DAC channel 1, [HIS] HIS 85)
   to forward power depend on the band enough to need one mapping per `tx_band` entry, or does
   one mapping hold for all bands within the margin of P-PWR-3?
   - Spec context: Table P-1 P-PWR-1; 0085 caps the drive at the key from this mapping.
   - Feeds: 0085, 0086; P-PWR-1, P-PWR-3; HIS-12.
