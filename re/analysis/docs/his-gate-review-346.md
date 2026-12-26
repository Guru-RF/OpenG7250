# HIS gate review 346: spec/draft 4bdad691..1996fbc7

Verdict: **CLEARED**, no findings. Three notes (N1 to N3), none blocking.
Cleared spec/draft head: 1996fbc7.

## Range
- 4bdad691 is an ancestor of origin/spec/draft 1996fbc7. Two commits (4cf33f89, 1996fbc7), no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com> on both.
- Files changed (+113 -17):
  - analysis/measurement-protocols.md;
  - analysis/operator-instruction-p-sen-3-leakage.md;
  - analysis/radio-day-checklist.md;
  - decisions/0105-keyed-measurements-before-calibration.md;
  - sources.md;
  - spec/CHANGELOG.md.
- Saved in .work/clean-room/r346/.
- openg7250 reports ff ok, lint 0 of 609, trace 0, regmap clean and scan clean.

## Scans
- Diff token scan: the hits are all MHz figures of the DG-503 and the comparison bands. These are bench equipment facts, not radio facts.
- Message scan: four MHz hits, the same figures.
- stock, V1.0.1, V2.0.1: 0. The word "factory" appears once, in 0.2a ("factory calibration points"), and it means the DG-503 maker's calibration, not the radio or its firmware.
- Removed asserts: none.

## The source, checked
I fetched [DG503-SM] from the public deltron.nl copy and read pages 1 to 5. Each claim the spec makes matches the manual:

| Claim | Manual |
|---|---|
| Frequency range 1.6–60 MHz and 125–525 MHz | 1.2 |
| Calibration points 14, 50, 145 and 435 MHz | 1.2 |
| 0–200 W | 1.2 |
| Accuracy "(+/- 5%)", without saying of reading or of full scale | 1.2 |
| Insertion loss less than 0.1 dB | 1.2 |
| 50 Ohm | 1.2 |
| HF forward power aligned at 28.5 MHz: Bird 4421 in line, 100 W on the Bird, DG-503 set to read 100 W | 2.4 |
| A final check on every calibration point "to assure DG-503 accuracy" | 2.6 |
| "5% tolerance" written only in the V/UHF steps | 2.2 H, 2.3 G |
| No continuous in-line or duty rating in the manual, so that one is ON8ST's statement, as sources.md says | — |

## Content
- **Set-up (0.2a, 0.3, checklist 2).** The meter sits between RF port 1 and the 60 dB attenuator.
  - 200 W is above the 100 W ceiling, and 1.6–60 MHz covers 1.8–54 MHz.
  - The insertion loss is under 0.1 dB, so the HackRF level at 100 W stays at about −10 dBm or slightly less.
  - Port 1 stays loaded.
  - Nothing in the bench condition, the 100 W ceiling, 0093, the caps of 0105 items 4 and 5, or 0025 changes.
- **The comparison.**
  - It runs once, before any step above 5 W.
  - The 5 W rows are taken first. A 25 W or 100 W row waits until 0105 items 4 and 5 let the cap reach it, and 100 W is read only as a high-power check. That is the same rule as step 8, so the power order stays safe.
  - The stop conditions are a disagreement above 3 dB, or an offset that moves by more than 3 dB between levels on one band.
  - Rows are logged as "0.2a-meter", and the raw HackRF values are kept beside the corrected ones.
  - Readings taken at 5 W or less before the comparison get the correction later. This is traceable and changes no power limit.
- **The DG-503 as reference.**
  - This is ON8ST's decision, dated in 0105 item 6's third note.
  - The second note's interim "cross-check only" stays as dated history and is clearly superseded.
  - Replacing the HackRF's error margin with a stated ±5 % is a gain. A meter reading continuously in line also lets ON8ST see the power directly during every keyed step.
- **Leakage (P-SEN-3 instruction).**
  - The correction is made through 60 dB at transmit levels and is correctly not carried to the bare port.
  - The −5 dBm limit and preconditions 1 to 7 are unchanged.
  - Set-up (c) now names the DG-503.
  - Keeping the meter in line for (a) does not touch the HackRF's protection. See N3 for the floor.
- **Clean-room.** Every change describes bench equipment and procedure. There is no hardware fact about the radio and no stock behaviour. D1 and D2 are not touched, and neither is the 0023 controller.

## Notes
- **N1. Label the narrowed range as the spec's reading.** The manual gives ±5 % with no frequency or level range (1.2). "±5 % between 14 and 50 MHz near high power; larger and not stated at 1.8 and 3.5 MHz and at low power" is the spec's own conservative reading: it comes from the HF calibration points (1.2) and the single 28.5 MHz, 100 W alignment (2.4). 0.2a, 0.3, 0105's third note and the checklist call it "the maker's ±5 % between 14 and 50 MHz". The narrowing is on the safe side, so this is not a finding. Suggested wording: "the maker's ±5 % (1.2), taken by the spec as holding between 14 and 50 MHz near high power, the HF calibration points and the 2.4 alignment; larger and not stated elsewhere". Separately, "factory calibration points" in 0.2a could read just "calibration points", as 1.2 has it.
- **N2. 7 and 10 MHz.** The text covers 14 to 50 MHz and also 1.8 and 3.5 MHz, but not 7 and 10.1 MHz. Yet 7 MHz is one of the comparison bands. Under the rule's logic they fall under "larger and not stated", like everything outside 14–50 MHz. Say so, for example "larger and not stated below 14 MHz (1.8 to 10 MHz) and at low power", so that a 7 MHz value does not get the ±5 % by default.
- **N3. The leakage floor with the DG-503 in line.** The DG-503 is a powered digital meter (13.8 V DC, LCD backlight, a processor; manual 1.1, 1.2 and the rear panel). In set-up (a) it sits in line at the bare port while the −90 dBm floor is read. If its own electronics couple anything into the line, the unkeyed reading rises. That raises step 2's threshold (four times the highest leakage) and makes the "RF while not keyed" detection less sensitive, which is the fail-open direction. This is unlikely, and the row names the meter, so it is traceable. Suggestion: when the meter stays in line for (a), read the floor with it switched off, or read it once with the meter on and once off and keep the higher reading only if they agree within the HackRF's noise. Otherwise take it out of line for (a).
