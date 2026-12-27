# HIS gate review 484: spec/draft eab90671..3af52667 (the KH1 radio-day row)

Verdict: **CLEARED**, no findings, one note (N1). 482 N1 is closed.
Cleared spec/draft head: 3af52667.

## Range
- eab90671 is an ancestor of origin/spec/draft 3af52667. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+1): analysis/radio-day-checklist.md (section 3).
- Saved in .work/clean-room/r484/.
- openg7250 reports ff, lint 0 of 609, trace 0 and scan clean.

## Scans
- Diff token scan: "PB14", a cleared HIS 85 name.
- stock, V1.0.1, V2.0.1, factory: 0.

## Content
A KH1 row after the keyed-timeout row. It cites HIS 90 KH1 (his/next 458f9882), 0147, A3.6 "Stall while keyed" and A3.9a item 1c.
- **(a)** RF at the load while keyed at limited power, then PB14 low with the FPGA's transmit enable still set: whether RF ends, and how fast.
- **(b)** A processor reset alone with the transmit enable set, with no RF-off write first: whether RF ends at the reset or stays until the start's ordered safe state writes the FPGA frame.
- RF is read at the load each time (the HackRF through the 60 dB attenuator and the DG-503, protocols 0.2a), on one time base with the command, with its uncertainty logged.
- **What it feeds:** the radio half of T-A3-82. So T-A3-82's move to the emulator loses nothing, and that closes 482 N1. It also feeds whether item 1c's RF gone may count from the bias at 0 and PB14 low (0147).

**Safety on the bench:**
- a keyed step within the 5 W cap, under the bench condition, after step 6;
- a test build that can drive PB14 low and reset the processor while keyed, never a release, with its own gate review and ON8ST's go;
- protocols 0.2a's stop rules;
- RF still present after (b) is ended by ON8ST at the supply.

That is the radio bench as agreed (no antenna, the attenuator into the HackRF, the dummy load, the least power needed). The worst case, (b) leaving RF on until the start's safe state or not at all, is bounded by the cap and ended at the supply.

## Note
- **N1. Where the answers go.** (a) and (b) ask hardware questions: whether PB14 low ends RF, and whether a reset clears the FPGA's transmit enable.
  - The neighbouring rows say "hardware facts for the HIS; the product side takes them from the cleared HIS". This row does not.
  - Add that phrase, so the readings go to the RE side, into HIS 90 KH1 and HIS 85 through the gate, and the product side (0147, item 1c) takes only what the gate clears.
  - Next commit. Not blocking.

## Clean-room
A test plan in cleared terms. No stock behaviour.
