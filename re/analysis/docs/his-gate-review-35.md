# HIS gate review 35 — clean-room check of spec/draft a40d53c..393412c and tb/v1.1 7e7ea269..c11b2b6

Asked by openg7250 on 2026-12-10. The question: do these ranges carry any
hardware fact beyond his/next 27a96e7a, or any stock behaviour?

**Ranges.**
- spec/draft: four commits (f63c9278, 44d715bf, 7ad30b06, 393412c1), 5 files,
  +33 −7.
- tb/v1.1: eight commits (f4d1f0aa to c11b2b6f), 39 files, +1605 −246. This
  includes the spec copy from spec/draft 44d715b and the new
  `product/refmodel/simulated-values.md`.

All twelve commits have the on8st noreply address as author and committer.
The diffs are in `.work/clean-room/r35/`. Added lines were scanned with
`scan.py` (pins, hex, MHz, ohms, stock, factory, vendor, manual, EEPROM,
crystal) and each hit was traced.

| Where | What | Source | Result |
| --- | --- | --- | --- |
| spec A3.9a item 1c, T-A3-80, CHANGELOG | the bias to 0 and PB14 low first, at the failure; INTERNAL_ERROR right after, before SEND is released | HIS 85 (bias channels 2, 7, 8; PB14 the PA DAC reset; their safe levels); 0131 | spec on HIS |
| spec Table M-6 `rx_lost`, T-B11-18, 0130 note | losses at a full CH394Q transmit buffer, and before packing | spec B11.7; the CH394Q name as in HIS 40 | spec |
| spec 0132 note | A2.4 notices to an old owner are not owner pushes | spec | spec |
| spec m4-evidence | emu-keys chain A bits min(i, 6); bands 6–9 share bit 6; "on the radio each band has its own measured bit (0.7-1)" | simulated (review 34); the measured bit comes from the radio | simulated |
| refmodel `simulated-values.md` | every simulated Annex P value with its source line; "none is a unit's value and none comes from the HIS"; pin facts and chain A bits not modelled | the model's own code | simulated |
| ditto: 23 A current maximum; the ATU tune time, "the manual's 10 s plus 1 s" | already in the cleared spec, Table A3-2 / A3-3, cited as [G7250-MAN], the public user manual; refmodel `safety.rs:35` and `radio.rs:178` at 7e7ea269 | not new |
| ditto: supply 11.73 V and 15.87 V (13.8 V ±15 %), UNKEY 10.5 V | the spec's design values, already traced as fixtures in review 22 | not new |
| radio-day checklist B6a | F1 reports RCC_CR and RCC_CFGR at entry; compared with the 64 MHz HSI at reset; "a fact for the HIS (HIS 10 F1-Q4), to the RE side through the gate" | HIS 10 F1-Q4 (open), RM0468 HSI reset clock; our time bounds | HIS, ours; the right direction |
| measurement-protocols, E-PINS | the build waits for the HIS pin facts (SEND, chain B TX bits, the transmit enable, PA10) | names of open HIS items | HIS |
| testbench code and catalogue | "hw.trace with PE0-PE10" (HIS 80); T-A3-80 fixtures `hw.trace`, `rf_off.fail`; sequence-number arithmetic | HIS 80; emulator fixtures | fine |

- No new pin, register, address or part beyond the cleared HIS.
- Nothing that the factory firmware does (its sequences, timings, values or
  formats). The manual-sourced values are public user documentation already
  in the cleared spec, not taken from the stock firmware.

**spec/draft a40d53c..393412c and tb/v1.1 7e7ea269..c11b2b6: CLEARED.** No
hardware fact beyond HIS 27a96e7a, and no stock behaviour.
