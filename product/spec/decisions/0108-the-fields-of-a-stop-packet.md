# 0108 — The fields of a stop packet

- Status: accepted (ON8ST, 2026-12-05, "accept every proposed decision as the answer sheet recommends", relayed by the openg7250 session); proposed 2026-11-30. From ctl's cross-check of its P2 encoders against
  tb's bench (ctl/main d3cb1c1, tb/v1.1 e9beb23), item 6, relayed by the openg7250 session.
- Date: 2026-11-30
- Builds on: 0022 §76, §78 (restart by the same host), 0020 §28 (packets not acted on); B5.4,
  A2.4 step 4.
- Question for ON8ST: does a stop packet (run bit 0) stop the session and change nothing else, so
  a restart by the same host uses the receive state in force before the stop (yes = (a))? Point 4
  (a stale stop releases) was added, and point 2 and the test amended, on 2026-11-30, after
  0108 went on the list.

## Context

B5.4 "Restart", item 1: after a stop, "the receive state set by the High Priority packet (DDC0
frequency, front end)" stays in force for the same host, and a run bit restarts the session with
it. B5.4 does not say whether the stop packet itself sets that state: a High Priority packet with
byte 4 bit [0] clear also carries a DDC0 frequency, a DUC0 frequency, PTT and the other fields. Two
hosts differ: tb's stop packet carries defaults (DDC0 7.1 MHz), ctl's keeps the last state. If the
stop packet's fields are taken, the two hosts restart on different frequencies.

## Decision (proposed default, (a))

1. A High Priority packet from the owner with the run bit clear stops the session (B5.4) and
   changes nothing else: its other fields (DDC0 and DUC0 frequencies, drive, PTT, CWX, the
   front-end fields of Table B7-2) are not applied.
2. A restart by the same host (B5.4 "Restart", item 1) uses the receive state in force before
   the stop. A host that wants another state sends it with, or before, the restarting packet
   (the set-up phase, B5.1a). The restarting packet is a High Priority packet acted on, so its
   own fields, the DDC0 frequency among them, apply as usual. So 0108 shows between the stop and
   the restart: the stop packet's fields change nothing, and the RF path, which follows DDC0
   while unkeyed (A3.1b), does not move. (Amended 2026-11-30, before acceptance, on a
   test-bench question: the first test could not tell the two readings apart, since every High
   Priority packet carries a DDC0 phase word and the restart's own word applies.)
3. The stop packet takes part in B11.6a's numbering like any packet acted on, so a host that
   numbers its packets keeps counting through the stop.
4. In the order filter of B11.6a, the stop packet's PTT and CWX request read as 0, whatever its
   bits. An accepted stop ends the transmission with the session (B5.4). A stale stop, one that
   numbered mode discards, is still a release of B11.6a "Release in a discarded packet": while
   the radio is keyed by PTT or CWX it unkeys (`TX_STATE` unkey reason 1, arm kept, `hp_release`),
   and the bit counts as 1 until an accepted packet reads 0. It does not stop the session and
   does not feed the watchdog (B5.6). (Amended 2026-11-30, before acceptance, from fw's review of
   fw-m2's prepared branch: the first text did not say how the order filter reads a stop
   packet's request bits.)

## Alternatives considered

- (b) The stop packet is acted on like any High Priority packet, and only then the session
  stops: its fields become the receive state that a restart uses. A host that fills its stop
  packet with defaults then restarts on them. This is [P2]'s plain reading, but it makes the
  restart depend on what each host puts in a packet that ends the session.

## Cost

- Firmware: the stop path skips the field handling of the High Priority packet.
- Host: none for a host that keeps its state in the stop packet; a host that sends defaults
  there sees no retune at the stop, and its restarting packet sets the state it carries.

## Consequences

- Spec B5.4 (one sentence in the stop and in "Restart" item 1), Table B7-2 (a note that the
  fields of a run-0 packet are not applied).
- Test (amended): host A runs with DDC0 at 14.2 MHz. It stops with a packet carrying DDC0
  7.1 MHz: no RF-path relay moves after the stop (rf.log shows the 14 MHz receive state kept);
  under (b) the relays would switch to the 7 MHz state. A restart packet with DDC0 at 14.2 MHz
  then moves no relay either, and DDC0 streams on 14.2 MHz (reference model).

## Sources

- Spec A2.4, B5.1a, B5.4, B11.6a, Table B7-2; decisions 0020, 0022; [P2] "Detailed operation".
