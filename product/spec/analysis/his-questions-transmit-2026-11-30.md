# Questions for the HIS: transmit path (2026-11-30)

> **Update 2026-12-05:** ON8ST accepted every proposed decision 0084–0115 as the answer sheet
> recommends (spec/draft bc0335a; (a) throughout, except 0094 (b), 0113 (c), 0114 (b), 0115 (a)),
> and the 14 emulator tests are numbered (T-A3-E01..E09 → T-A3-69..77, T-B10-E01..E05 →
> T-B10-49..53). Where this file calls those decisions or tests "proposed", they are now accepted
> and in force; the proposed Annex P encodings are in Table P-1.

> **Update 2026-12-05 (HIS gate review 12):** the cleared HIS (his 4f058e5, cleared at f79604b)
> answers part of question 1 and gives a radio check for every other open part. No question is
> fully answered; see "Mapped onto HIS 85 (gate review 12)" at the end.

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

## Mapped onto HIS 85 (gate review 12, 2026-12-05)

Source: the cleared HIS at his 4f058e5 (cleared at f79604b by gate review 12): `85-rf-control.md`
"Keying: lines, levels and constraints", "Safe state at reset", "SPI1", "SPI2", "Open"; and
`80-rf-fpga.md` "0x01 frame and DDC0" and its open list. Tags are the HIS's own. "Answered" means
the HIS gives a fact with a tag; PROBABLE and HYPOTHESIS answers still need the radio check the HIS
names before an Annex P value rests on them.

| Q | Part | State | HIS answer (tag) | Radio check the HIS names |
|---|------|-------|------------------|---------------------------|
| 1 | Which lines change, and to which level | answered | T/R transmit levels: PF4 low, PF6, PC7, PH11 high (PROBABLE); chain A bit 7 set in transmit, clear in receive (PROBABLE); bits 0–6 the TX low-pass filter for the band; chain B preamp and attenuator at their off value in transmit (PROBABLE); bias channels 2, 7, 8 at their transmit values, 0 otherwise | — |
| 1 | What each T/R line does; which is the rear SEND | open | function of each line HYPOTHESIS; one of PC7, PF6, PH11 is likely SEND (HYPOTHESIS); PF4 not named as a SEND candidate, its function open; chain A bit 7 "a T/R relay or PA-enable line" (HIS 85) | the rear SEND contact against each line while keying into a dummy load. Updated 2026-12-25 (spec 77b16ffd to 8686ac46: A3.6 after Table A3-6b takes PC7, PF6 and PH11 each as SEND at the unkey until P-SYS-8 names the line): the check must settle three things, each a hardware fact for the HIS: (a) which of PC7, PF6, PH11 is the rear SEND; (b) PF4's function; (c) what chain A bit 7 drives, a T/R relay or the PA enable. Bench terms in `analysis/radio-day-checklist.md` section 3, row "The rear SEND contact, PF4 and chain A bit 7" |
| 1 | Order | answered as constraints | no RF drive until the T/R lines and chain A bit 7 are in transmit and the relays have settled; no switch back to receive while RF is present, the drive goes first; bias at 0 whenever not transmitting (HIS 85 "Safety constraints"). These match A3.9a item 4 and A3.6; the HIS gives no order among the T/R lines themselves | relay settle time: a radio check (P-RF-2) |
| 1 | FPGA transmit enable | answered, PROBABLE | the 0x01 configuration frame carries transmit status bits; that they are the FPGA's transmit enable is PROBABLE, and that they sit in byte 0 is PROBABLE (HIS 80) | the capture on the radio including transmit (`90-needs-hardware.md`) |
| 1 | Third tuning word (offset 19) as the transmit word | open | HYPOTHESIS, unchanged (HIS 80) | the same capture including transmit (P-TX-1) |
| 2 | Bias settle time | open | not known (HIS 85 "SPI2 PA DAC") | drain current and bias voltage on a scope against the T/R line edges, keying into a dummy load |
| 2 | Does releasing PB14 add to it | open | not addressed; HIS 85 gives only PB14 low forcing all outputs to VrefL (VERIFIED) | none named; the same scope check, with PB14 released at the key and before it |
| 3 | PA10 at every key and unkey | open | raising PA10 drops all of chain A's outputs together, the filter relays and bit 7 (HYPOTHESIS, from the register's kind, itself HYPOTHESIS) | with a TX filter selected and bit 7 set, raise PA10 and watch the relays and forward power into a dummy load |
| 4 | Drive mapping per band | open | a radio measurement (HIS 85 "SPI2 PA DAC") | forward power against the drive code on each band, into a dummy load (protocol 5) |

What follows for the spec, none of it a change now:
- 0088 (accepted (a), the arm opens nothing) is unaffected. Whether PA10 may be toggled at every
  key stays open until question 3's radio check; until then the spec text stands as written
  (Table A3-6b row PA10).
- The bias settle time (question 2) joins the key latency under 0088 (a); its value enters the
  98.75 ms check with `t_rf_off` and `t_settle` once measured.
- P-TX-1 and the transmit enable stay in the freeze rule; P-PWR-1 per band or single follows
  protocol 5.
- Nothing here needs a new decision; the open parts go to the radio days. `open-questions-his.md`
  HIS-07, HIS-10 and HIS-12 keep their entries.
