# HIS gate review 340: spec/draft 6bf91e4b..cb9bdae7 (the reserved radio bench)

Verdict: **CLEARED**, no findings. Five notes (N1 to N5), none blocking. N1 and N2 are recommendations for ON8ST before the high-power steps.
Cleared spec/draft head: cb9bdae7.

openg7250 asked for the stop rules and the per-step power table to be checked against the safety rules in particular.

## Range
- 6bf91e4b is an ancestor of origin/spec/draft cb9bdae7. There are four commits and no merges, and author and committer are on8st <258096273+on8st@users.noreply.github.com> on all four:
  - da1e2a11: protocols 0.2a, the bench, its bench condition, stop rules and the per-step table; the radio-day list;
  - 90ee553d: the HackRF reading through 60 dB as the meter (0105 item 6, dated note), and the −43 dBc sanity check;
  - ba9e4fa4: the leakage read once by ON8ST with a mini analyser at the port, and the operator instruction;
  - cb9bdae7: ON8ST's choice (A), the unkeyed reading counts as protocol 4 step 1's leakage. Added to the review by openg7250.
- Files changed:
  - analysis/measurement-protocols.md;
  - the new analysis/operator-instruction-p-sen-3-leakage.md;
  - analysis/radio-day-checklist.md;
  - decisions/0105 (a dated note under item 6);
  - spec/CHANGELOG.md.
- No normative text in network-interface.md changes.
- Saved in .work/clean-room/r340/ (diff.txt for the first three commits, diff2.txt for cb9bdae7, diff-all.txt, msgs, and protocols.md at the head).
- openg7250 reports ff ok, lint 0 of 609, trace 0 and scan clean on each commit.

## Scans
- Diff token scan hits:
  - the 50 MHz step, kHz and MHz analyser settings;
  - the existing SEND row naming PC7, PF6, PH11, PF4 and PA10. These are cleared HIS 85 names in text that is already cleared, and only the bench-condition clause changed in that row.
  - "stock firmware stays reinstallable", "the EEPROM read only" and "factory firmware". These are rules (0025, D2) and step 1a's existing capture, which is on the RE side through the gate. No stock item is described.
- Message scan hits: stock and EEPROM in da1e2a11's stop-rule summary, and kHz and MHz. These are the same rules; no withheld item is described.

## Stop rules (0.2a, the operator instruction)
- **A changed set-up brings back the old rule.** An antenna, another load or the attenuator out means TX only after measured values and an explicit go from ON8ST. The mismatched loads of 2.5 and of S1, S2 and `P_min` are named as such a change, so those steps are "no" in the table. Correct, and on the safe side.
- **Never above 100 W.** The flag's cap is never set above 100 W, whatever a band's maximum is. The attenuator and dummy load are rated 100 W. See N1 for what the figure rests on.
- **Stock stays reinstallable.** No write to the vendor bootloader or the option bytes, the EEPROM read only, the SWD route writes a slot range only, F1 reads the option bytes only. This matches 0025 and D2, and B5's row now says it too.
- **What stays in force.** 0093 (P-SYS-1 before the first key), 0105 items 4 to 6 (the 5 W cap, raised only after the meter is read at the cap in force; the provisional limits; the operator at the bench) and 0.2's rules (30 s per key, supply never above 13.8 V + 15 %, no check raises a limit). The bench condition replaces only "ON8ST's go" (step 1a, E-GO) while the set-up holds. It does not lift any decision.
- **The leakage instruction's stops.** No keying, no P2 session and no measurement flag while the analyser is on a port. Without the flag and a session the measurement build cannot key, so two independent conditions protect an analyser connected directly to the port. Further stops: above −20 dBm, at a relay click, or at a `TX_STATE` or fault change. The 60 dB attenuator and HackRF go back on port 1, checked by eye, before the bench condition applies again. Sound.

## Per-step power table
- Steps 1, 2, 3, 3b and 3c: no RF from the radio. Step 1a: the factory firmware at its lowest power, under 0.2's rules (30 s, operator).
- Step 4 (bias): zero DUC samples and the 5 W cap. Steps 6 and 7 (2.3 to 5 W; 2.4 at 50 %, 2.5-b at 25 %): limited, within the cap.
- Step 8: up to each band's maximum, at most 100 W, the cap raised step by step with a reading at each cap. That is 0105 item 4's procedure.
- Steps 9 (3.3) and 10 (T1–T4, under-voltage, 50 MHz maximum): high power only where the claim depends on it, and at most 100 W. `P_ssb_mean`: a PEP within the cap, scaled.
- The rows follow "the least power the measurement strictly needs". Each high-power row names why the claim depends on it. See N3 on one row's order.

## Content
- **The HackRF as the meter (0105 item 6, dated note).** ON8ST accepts the HackRF reading plus 60 dB in place of the external wattmeter, absolute power included, with no calibration, on this bench only. "On any other set-up this item stands as written." This is recorded faithfully as ON8ST's decision. See N1.
- **The −43 dBc sanity check.** Two HackRF gains 10 dB apart, the dBc within 1 dB, the harmonic 10 dB above the floor, the fundamental within the rated input. This is a sound way to tell the radio's harmonic from one made in the receiver. If it fails, the harmonic rows do not count and the 50 MHz step stops before the cap is raised.
- **Choice (A) (cb9bdae7).** The unkeyed reading at the port is step 1's leakage. P-SEN-3 is set by step 2 as written, the larger of 4 times the leakage and the forward word's unkeyed noise. The keyed zero-sample leakage is not measured, and the P-SEN-3 file says so in `note` and names the instruction as its method. Recorded faithfully. See N4.
- **Clean-room.** Bench procedure, equipment and ON8ST's decisions only. Step 1a's capture stays on the RE side: the 301 N1 wording on the SEND row is unchanged. There is no new hardware fact on the product side and no stock behaviour.

## Notes
- **N1 (for ON8ST, before step 8).** The HackRF's absolute power reading is uncalibrated, and its accuracy has no stated figure. Two things rest on it on this bench:
  - "never above 100 W", the rating of the attenuator and dummy load, and the HackRF's own input margin;
  - the unit values P-PWR-1 and P-SEN-1, whose forward-power law the safety limits use after the radio phase.

  If the reading is low by a few dB, the radio is calibrated to give more than it reports. Recommendation: before the cap is raised above 5 W (step 8), cross-check the HackRF reading at one or two powers against an independent reading of the same signal (for example the mini analyser through the same 60 dB). Record the difference in each power file's `equipment` or `note`. Until then, keep the highest cap with a margin below 100 W equal to that difference. This does not change ON8ST's choice; it makes the 100 W stop rule checkable.
- **N2 (equipment).**
  - At 100 W the HackRF sees about −10 dBm. Record its rated maximum input from its documentation in `equipment`. Keep its front-end amplifier off, with the gains no higher than the reading needs, in every step above 5 W: a fault that drives above the cap then still stays within its input rating.
  - Also record the attenuator's continuous rating. 0.3 asks for the band maximum continuous for 30 s, and the steady-state steps of 10 run at the cap.
- **N3 (order).** The table's row for protocol 4 step 5 (RF-gone decay at the band maximum, up to 100 W) sits under step 5. A band maximum needs the cap raised by step 8, and "each step uses only values that earlier steps have set; the cap ... is raised only after the step before it has passed" (protocols section 0.1). So the decay runs after step 8, not in step 5's slot. Worth saying in that row or in the radio-day list. This tension was already in protocol 4 step 5; the table only makes it visible.
- **N4 (choice (A), the safe direction).** The keyed zero-sample leakage, with the PA biased and T/R at transmit, may be higher than the unkeyed reading. If so, the threshold, and with it `P_rf_off` (step 5 sets it equal), sits too low for zero-sample runs inside a transmission. The radio then trips "RF while not keyed" (A3.9a item 6), or check 4-d (98.75 ms) fails. Both fail closed, so this is not a safety gap. On the radio, the first keyed tests with the zero feed (0.2's "zero" feed) show it; a trip there points to this, not to the image.
- **N5 (the E-GO assert).** fw's removal of the E-GO assert in `BoardRf::key` comes as its own reviewed commit. In that review the gate will check two things:
  - only the E-GO term goes;
  - the 0093 gate (P-SYS-1 shown or mitigated), the E-PINS gate (`safety::keyseq` refusing to key without SEND), the measurement flag and the caps stay in the firmware.
