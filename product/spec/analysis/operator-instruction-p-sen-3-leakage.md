# Operator instruction: the P-SEN-3 leakage reading with the mini spectrum analyser

- Status: analysis, 2026-12-26. Bench instruction for ON8ST, one page. Changes nothing
  normative. From ON8ST's word of 2026-12-26 (relayed by the openg7250 session): protocol 4 step
  1's leakage at 0.3's −90 dBm is measured once, by ON8ST, manually, with ON8ST's mini spectrum
  analyser directly at the radio's port (not through the 60 dB attenuator), recorded with the
  instrument and the date (`analysis/measurement-protocols.md` 0.2a and 4).
- Stop rule: **no keying while the analyser is on a port.** The analyser on a port is a changed
  set-up (0.2a): the bench condition is suspended until the reserved set-up is restored.

## What this reading gives, and what it does not

Protocol 4 step 1 as written reads the leakage **keyed**, with all-zero DUC samples at full drive,
because the check "RF while not keyed" also runs inside a transmission in a run of zero samples
(Table A3-2; A3.9a item 6), with the PA biased and the T/R path at transmit. With no keying while
the analyser is on the port, this instruction reads the **unkeyed** leakage only: the radio in its
receive state, the PA bias at 0 (A3.6). That reading and the forward word's unkeyed noise give a
threshold for the unkeyed case (with check 4-c). ON8ST decided on 2026-12-26 (choice (A), last
section) that this unkeyed reading counts as step 1's leakage, and P-SEN-3 is set from it as
written.

## Before

1. The radio powered from the laboratory supply at 13.8 V, running the measurement build of step 3c
   (the build that is to key later; not the factory firmware, whose idle state is not this
   firmware's), its start lines read through `READ_LOG` as in protocols 0.1. No P2 session open, no
   measurement flag set, nothing keyed; `check` shows the safe state and `tx` bit 4 = 0.
2. The analyser's input rating read from its label or manual, and noted; its own floor read with
   its input terminated in 50 Ω at the settings below, and noted.
3. Port 2's dummy load stays. Remove the 60 dB attenuator and the HackRF from port 1; connect the
   analyser to **port 1** by a short 50 Ω cable. Then, as a second run, the analyser on **port 2**
   with the dummy load on port 1 (until P-ANT-1 it is not known which port transmits).

## Settings and readings

4. For each `tx_band` entry with a maximum above 0 W (the record's list; a 0 W entry, 50 MHz until
   P-PWR-2, named and also read): centre frequency the entry's centre, span 100 kHz, resolution
   bandwidth 1 kHz (narrower if the analyser's floor at 1 kHz is not 10 dB below −90 dBm), peak
   hold over 10 s. Then one sweep 1.8–54 MHz at RBW 10 kHz, peak hold 30 s.
5. Beside each band reading, 20 forward raw words through `GET_SENSORS_RAW` (0098; g7250ctl's
   sensors log), for protocol 4 step 2's noise term and check 4-c.

## What to record

6. Per port and band: `band_index`, centre Hz, span, RBW, the peak in dBm and its frequency, the
   analyser floor at the same settings, the mean and spread of the 20 forward raw words. The wide
   sweep's highest peak and its frequency. In `equipment`: the analyser's model, serial, firmware
   and its input rating, the cable; the date and time; the radio's build and its start lines; the
   supply voltage. The bias codes as 0 (unkeyed, A3.6). A peak within 3 dB of the analyser's floor
   is recorded as "at floor" with the floor's value, an upper bound.

## Stop rules

7. No keying, no P2 session and no measurement flag while the analyser is on a port.
8. Stop and disconnect the analyser if any reading exceeds −20 dBm, if a relay clicks, or if the
   radio's state changes (`TX_STATE`, a fault): the radio is not in the state this reading assumes.
9. After the reading: the analyser off the port, the 60 dB attenuator and the HackRF back on port 1
   and the dummy load on port 2, checked by eye; only then does the bench condition of 0.2a apply
   again.

## ON8ST's choice (2026-12-26): (A)

The keyed zero-sample leakage of step 1 is not read by this instruction. Of (A) the unkeyed
reading as step 1's leakage, (B) a keyed reading behind an attenuator rated 100 W, or (C) another
basis, ON8ST chose **(A)** (relayed by the openg7250 session): the unkeyed reading with the
analyser directly at the port counts as protocol 4 step 1's leakage, and P-SEN-3 is set from it as
written, its threshold the larger of four times the highest leakage and the forward word's
unkeyed noise (protocol 4 step 2). The keyed zero-sample leakage is not measured; the P-SEN-3 data
file says so in `note` and names this instruction as step 1's method.
