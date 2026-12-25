# HIS gate review 301: spec/draft 8686ac46..be19c651

Requested by openg7250 on 2026-12-25. One pushed commit on the product side (the spec). It is
radio-plan text only, and nothing in it runs without ON8ST's go. It names the radio check that
settles three things:
- (a) which of PC7, PF6 and PH11 is the rear SEND;
- (b) what PF4 does;
- (c) whether chain A bit 7 drives a T/R relay or the PA enable.

openg7250 asked for a special check that the unkeyed bit-7 step is safe under 0125, 0127 and
the stock-reinstallable rule.

## Range checks
- 8686ac46, the cleared spec head, is an ancestor of be19c651. origin/spec/draft is be19c651.
- There is one commit and no merges. Author and committer are on8st.
- 5 files changed, 24 lines in and 5 out:
  - Annex P's P-SYS-8 row and the CHANGELOG;
  - his-questions-transmit question 1;
  - the radio-day checklist (section 3's row and section 4.3 point 5);
  - measurement protocols 0.7 step 6.
- Saved for the record: .work/clean-room/r301/diff.txt and msgs.txt.

## Clean-room scan
- The scan hits only the cleared HIS 85 names (PC7, PF6, PH11, PF4, PA10, chain A, bit 7).
- "Factory firmware" appears once, in the radio-day row: step 1a runs the factory firmware on
  the radio. That names a test step. It carries no stock value or sequence.
- The messages have no hits for "stock", "V1.0.1", "V2.0.1" or "factory".

## Safety of the unkeyed bit-7 step (step 3b, frame 0x80, T/R state 0)
- **0125.**
  - Item 2 lets `RF_PATH_TEST` take any chain A frame (bits 0 to 7) with T/R state 0 or 1.
  - PB14 is held low for the whole test state: the PA DAC is at VrefL, so drive and bias are 0
    (HIS 85, VERIFIED).
  - No DUC I&Q is accepted, and nothing is keyed. There are dummy loads on both ports.
  - The command writes chain A and the T/R lines only, never an FPGA frame. So the FPGA's
    transmit enable is never set, which is the case KH1 leaves open.
  - Item 4 returns every output to its safe level after 2 s, at any session start, at fault
    entry and at reset.

  So frame 0x80 is a test state that 0125 already permits. The radio can give no RF in it,
  whether bit 7 is a T/R relay or the PA enable.
- **HIS 85's "bit 7 MUST be clear while not transmitting".** That rule is for running
  firmware. 0125, accepted, makes the bounded exception for the measurement build's test state
  under the conditions above. This step adds nothing beyond that exception.
- **0127.** The 2-byte form is used, so the ATU latches are not written and 0127's power-off
  rule does not apply. The passive, high-impedance probe on the rear SEND contact is 0127's own
  allowance: at most 15 µA, and it keys nothing.
- **The stock-reinstallable rule.**
  - Step 1a runs the factory firmware as installed. Step 3b runs a measurement build installed
    the usual way.
  - Neither step writes the bootloader or the option bytes, and neither writes the EEPROM.
    Both only read pins with probes.

  The radio stays reinstallable to stock.
- **Step 1a.** The factory firmware is keyed through the controller at the lowest power into a
  dummy load, with passive probes. The radio behaves as stock, and the bench only listens. That
  is safe, given ON8ST's go.

The step is safe.

## Notes
- **N1 (what step 1a yields).**
  - **(a) is a hardware fact.** It holds when exactly one of PC7, PF6 and PH11 follows the rear
    SEND contact at both edges: that line is wired to SEND.
  - **(b) and (c) are the factory firmware's choices.** The text records them as "the edge
    order of PF4 and of bit 7 against the T/R lines, the relay clicks and forward power". That
    order is a sequence the factory firmware chose. The edge order, and the times between
    edges, stay on the RE side. A function read from them is at most PROBABLE in the HIS, and
    the order itself never reaches A3.9a.
  - **The 3b step is cleaner for (c).** Frame 0x80 alone with T/R state 0 is our own test
    state, so what it shows is a hardware fact.
  - **What to add:** one clause in the radio-day row saying that step 1a's edge order is for the
    HIS's tags only and not an order for the spec.
- **N2 (reading the 3b result).** "No change as not a T/R relay" reads more into a null result
  than it shows. Two cases:
  - **No drop and no click:** bit 7 is "not shown to switch the receive path". The PA enable is
    then likely but not shown.
  - **A drop or a click:** that does show a relay on the antenna path.

  Suggested wording: "no change: not shown to be a T/R relay (PA enable not shown either)".
- **Nit.** In protocols 0.7 step 6, the words "(a fact for the HIS either way) It goes" lack
  the full stop before "It".

## Verdict
CLEARED, no findings. The cleared spec head becomes be19c651. N1, N2 and the nit go to spec.
