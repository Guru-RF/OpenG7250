# 0144 — A DDC0 set-up that waits for the safe state

- Status: accepted (ON8ST, 2026-12-16, (a), relayed by the openg7250 session); drafted
  2026-12-16. From the openg7250 session.
- Date: 2026-12-16
- Builds on: B6.1 and 0042 (no FPGA configuration frame outside the A3.6 safe state, since its
  status byte may hold a transmit enable; [HIS] HIS 80, HIS 85), B6.5 (a rate change while running
  SHOULD take effect without a stop), B6.8 (DDC0 frequency from High Priority bytes 9–12), B11.7
  (planned pauses: skipped numbers without byte 30 bit [0], no `rx_lost`), `STREAM_STATUS` (B5.8,
  Table B8-2: pushed on change), Table B8-3 stream reasons and their order (0042, 0142), T-B10-55
  and the emulator keying and DDC0 build (Annex P; 0142 addendum).
- Question for ON8ST: when a new DDC0 set-up cannot be written because the RF section is not in
  the safe state, may DDC0 wait for the safe state with a reason of its own in `STREAM_STATUS`
  (yes = (a))?

Applied (2026-12-16, at acceptance): B6.1 one sentence; B6.5 and B6.8 pointers; Table B8-3 stream
reason 16 and its place in the order (register-map.yaml regenerated); B11.7 the wait as a planned
pause; Annex P "Emulator keying and DDC0 build" names the new row; T-B10-55 (rates set only while
disarmed); new T-B6-29.

## Context

A new DDC0 set-up needs a new FPGA configuration frame: a rate change (DDC-specific packet,
port 1025, bytes 18–19; B6.5) and a retune (High Priority packet, port 1027, bytes 9–12; B6.8)
(B6.1; P-RX-2). B6.1 forbids a configuration frame unless the RF section is in the A3.6 safe
state, because its status byte may hold a transmit enable ([HIS] HIS 80, HIS 85; 0042). While TX
is armed or keyed the RF section is not in that state, so the frame cannot be written.

The spec does not say what DDC0 does meanwhile. A firmware that keeps B6.1 holds the new set-up
and sends no DDC0 packet until the disarm, while `STREAM_STATUS` still reads DDC0 running: the
host sees its stream stop and is not told why. A host that moves its VFO while armed (most hosts
arm for the whole session, or at the first PTT) sees reception go silent with no cause.

## Decision ((a), accepted)

1. **B6.1 holds.** No configuration frame is written outside the A3.6 safe state.
2. **Taking effect.** While armed or keyed, a new DDC0 rate or frequency takes effect when the RF
   section is next in the safe state: at the disarm, or when an unkey ends in it. The firmware
   holds only the newest set-up; a later change replaces it.
3. **Reason 16.** A new `STREAM_STATUS` stream reason 16, "set-up waits for the safe state"
   (DDC0 only), shows from the first pass of the firmware that holds the new set-up until the
   frame is written. Bit 7 (running) is then clear. Like every `STREAM_STATUS` change it is pushed
   on change (Table B8-2). In the order of Table B8-3 it comes right after 15 (the keyed pause) and
   before the stream parameters 3, 4 and 7; a rate that is not offered is refused (3) and is no
   set-up held, so 16 does not apply to it.
4. **A planned pause.** No DDC0 packet is sent while reason 16 shows. The samples of the wait are
   discarded on the host's command, as at a rate change or a retune (B11.7): at the resume the
   sequence numbers skip by the packets not sent, without byte 30 bit [0], and count in neither
   `rx_lost` nor `rx_late` (Table M-6). The first packet after the resume holds samples of the new
   set-up only (B6.5, B11.7).
5. **T-B10-55.** The run on the emulator keying and DDC0 build that carries `ddc0_keyed_max` 48
   (Annex P) sets each DDC0 rate (48 for the keyed run without a pause, 192 for the pause of reason
   15) while TX is disarmed, before the arm, and changes no rate while armed. T-B10-55 so judges
   reason 15 only; reason 16 is judged in the new T-B6-29, not there.
6. **Spec text.** B6.1 gains one sentence; B6.5 and B6.8 point to it; Table B8-3 gains reason 16
   and its place in the order; B11.7 names the wait among the planned discards; Annex P names
   T-B6-29 among the runs of the emulator keying and DDC0 build; T-B10-55 as item 5; a new T-B6
   row: a rate change and a retune while armed give reason 16 and no DDC0 packet; after the disarm
   the stream resumes at the new set-up, skips at least one sequence number, with no byte 30 bit
   [0] and no rise of `rx_lost`.

## Alternatives considered

- (b) **Refuse the change while armed** (a reason, the old set-up kept, the host must send it
  again after the disarm). A VFO move while armed would never take effect: [P2] sends the High
  Priority packet on change, and a host that does not send the frequency again after the disarm
  stays on the old one without knowing.
- (c) **Write the frame while armed with the TX bits off.** DDC0 would follow a retune at once.
  It needs the meaning of the frame's status byte and which bits enable transmit, which is a gate
  question ([HIS] HIS 80; P-RX-2) and a HIS change; it may come later as its own decision, and
  reason 16 would then no longer occur while armed.
- (d) **Leave it.** DDC0 silent while `STREAM_STATUS` reads running; no pass criterion, and a
  host cannot tell a wait from a fault.

## Recommendation

(a). It keeps the safety rule of 0042 whole, tells the host why reception stopped, and lets every
change made while armed take effect at the next safe state without the host sending it again.
The wait reuses B11.7's planned pause, so no counter changes meaning. (c) can follow once the gate
clears the status byte.

## Cost

- Spec text: as item 6.
- Firmware: hold the newest set-up, write it at the disarm or the unkey's safe state; reason 16
  while it waits; the skip at the resume.
- tb: one new row, and T-B10-55's run set-up. Hosts: none required; a host may show reason 16.

## Consequences

- Applied as above. fw: the held set-up, reason 16 and the skip at the resume; tb: T-B6-29 and
  T-B10-55's rates set while disarmed; emu: none.

## Sources

- Spec A3.6, B5.8, B6.1, B6.5, B6.8, B11.7, Table B8-2, Table B8-3, Table M-6, Annex P "Emulator
  keying and DDC0 build", T-B10-55; decisions 0042, 0142; [HIS] HIS 80, HIS 85; [P2] DDC specific
  packet and High Priority packet; ON8ST's choice relayed by the openg7250 session (2026-12-16).
