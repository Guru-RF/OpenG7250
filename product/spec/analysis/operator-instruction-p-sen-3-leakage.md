# Operator instruction: the P-SEN-3 leakage reading with the HackRF at the port

- Status: analysis, 2026-12-26. Bench instruction, one page. Changes nothing normative. From
  ON8ST's words of 2026-12-26 (relayed by the openg7250 session): protocol 4 step 1's leakage
  (0.3's −90 dBm) is read once, unkeyed, with the HackRF directly at the radio's port, **without
  the attenuator**, in place of the mini spectrum analyser named earlier that day. The host runs
  the measurement (automated); ON8ST only rewires, on the host's call
  (`analysis/measurement-protocols.md` 0.2a and 4 step 1).
- ON8ST's choice (A) stands: the unkeyed reading counts as step 1's leakage, and P-SEN-3 is set
  from it as written, its threshold the larger of four times the highest leakage and the forward
  word's unkeyed noise (protocol 4 step 2). The keyed zero-sample leakage is not measured; the
  P-SEN-3 data file says so in `note` and names this instruction as step 1's method. If the keyed zero-sample leakage is higher than the unkeyed reading, the threshold and `P_rf_off` (set equal to it, step 5) sit low: then a "RF while not keyed" trip, or a 4-d fail, in the first keyed tests with a zero feed points to this choice, not to the image; it fails closed (gate review 340 N4).
- The HackRF is not calibrated for absolute values at a bare port: the DG-503 correction of 0.2a
  is made through the 60 dB attenuator at transmit levels and does not apply here, and the DG-503
  does not read at these levels; ON8ST accepts the HackRF's accuracy at the port as a known error
  margin. Its readings are logged as read,
  converted to mW. At the port without the attenuator its input must stay below −5 dBm
  ([HACKRF-DOC], "Maximum input power"). The preconditions keep it there: a key would pass −5 dBm
  before any stop could act. The −20 dBm stop only catches an unexpected signal early.

## The three set-ups, each rewired by ON8ST on the host's call

- (a) the HackRF directly on port 1, the 100 W dummy load on port 2; the DG-503 may stay in line
  between port 1 and the HackRF (passive, insertion loss under 0.1 dB, [DG503-SM] 1.2; ON8ST,
  2026-12-26), named in the row if it does. The DG-503 is powered (its display and processor), and
  its own noise would raise the reading, the fail-open direction (a higher leakage raises P-SEN-3's
  threshold): if it stays in line, it is switched off for the readings of (a), or each band is
  read with it on and with it off, both logged, and the off reading counts; or it is taken out for
  (a) (gate review 346 N3);
- (b) the HackRF directly on port 2, the dummy load on port 1 (until P-ANT-1 it is not known
  which port transmits);
- (c) back to the reserved bench: the DG-503, the 60 dB attenuator and the HackRF on port 1, the dummy load on
  port 2.

## Hard preconditions before every call for (a) or (b)

Checked by the host and logged, before each call that puts the HackRF on a port without the
attenuator. If any one is not met, there is no call and no rewiring:
1. this firmware's measurement build runs (the step 3c build, its start lines read through
   `READ_LOG`, protocols 0.1), never the factory firmware;
2. no P2 session and no other controller session is open; the host's own reads open none;
3. the TX lock is closed: the record's `tx` bit 4 = 0, the calibration set incomplete (P-SEN-3
   itself is part of it, A1.12);
4. `TX_ARM_STATE` not armed, and no measurement flag set;
5. the safe state confirmed (`check`);
6. a physical layer that holds whatever firmware runs, confirmed by ON8ST with each rewiring call:
   the CTRL cable to the head disconnected (or the head off); nothing on the rear PTT, KEY or
   SEND/ACC contacts; the host's PTT fixtures off (gate review 341b N1);
7. the HackRF receive only: its antenna-port bias tee off (no DC onto the radio's port), its
   front-end amplifier off unless a band's floor needs it (then on for that band only, named in
   the row); both recorded in `equipment` and in the precondition log (N2).

## While the HackRF is on a port without the attenuator

- No keying, no P2 session, no measurement flag, no arm and no `RF_PATH_TEST`, by anyone:
  `RF_PATH_TEST` needs no flag and no session and moves the T/R lines (0125; gate review 341b N3). The bench condition of
  0.2a (transmit without a separate go) does not apply. Transmit is allowed again only after (c)
  is restored and ON8ST has confirmed it.
- The host stops, and calls for (c) at once, if any reading exceeds −20 dBm at the HackRF, if a
  relay clicks, or if the radio's state changes (`TX_STATE`, `TX_ARM_STATE`, a fault, a reset).

## The measurement, in each of (a) and (b)

1. For each `tx_band` entry (the record's list; a 0 W entry, 50 MHz until P-PWR-2, read and
   named): centre frequency the entry's centre, span 100 kHz, resolution bandwidth 1 kHz, peak hold
   over 10 s. Then one sweep 1.8–54 MHz at RBW 10 kHz, peak hold 30 s.
2. The HackRF's floor at the same settings, per band and for the sweep: read with its input
   terminated in 50 Ω (before (a) or after (b), the host's choice, named in the file), its gain
   settings as in the reading.
3. Beside each band reading, 20 forward raw words through `GET_SENSORS_RAW` (0098), for protocol 4
   step 2's noise term and check 4-c.

## What to record

Per port and band: `band_index`, centre Hz, span, RBW, the peak in dBm and its frequency, the
HackRF floor at the same settings, the mean and spread of the 20 forward raw words. The sweep's
highest peak and its frequency. Where a band's floor is not at least 10 dB below −90 dBm, its
reading is an **upper bound**, named so in the row (`"upper_bound": true`), and step 2 uses it as
read. In `equipment`: the HackRF's model, serial, firmware and gain settings, its bias tee (off) and
front-end amplifier (off, or on for the bands named), the cable, the
termination; the set-up, (a) or (b); the date and time; the preconditions' log; the radio's build
and its start lines; the supply voltage; the bias codes as 0 (unkeyed, A3.6).
