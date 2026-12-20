# 0146 — The TX enable bit in P-RX-2's byte 0

- Status: accepted (ON8ST, 2026-12-20, (a), relayed by the openg7250 session); proposed
  2026-12-20. From fw-m4's finding on the receive frame after the HIS update of his/next 72c99f8b
  (gate review 186, HIS 80), relayed by the openg7250 session; draft by this session the same day.
- Date: 2026-12-20
- Builds on: 0042 (no configuration frame written outside the A3.6 safe state, since its status
  byte may hold a transmit enable; B6.1), 0060 (P-RX-2 from the unit's factory calibration, the
  P-RX-2 route), 0094 and 0096 (the freeze rule), 0119 and 0120 (a set validated as a whole; a
  stored entry that fails the check at start counts as not held); A1.12 items 1 and 2, B6.1,
  Annex P Table P-1 P-RX-2 and "P-RX-2 route", T-B6-28.
- Question for ON8ST: may `SET_CALIBRATION` refuse with status 48 a P-RX-2 in which any rate's
  byte 0 has bit 2 set, now that HIS 80 names bit 2 the FPGA's TX enable (yes = (a))?

Applied (2026-12-20, at acceptance of (a)): Annex P Table P-1 P-RX-2 (bit 2 = 0 in every entry, a
set with it does not decode, 48; a stored one not held at start, DDC0 reason 2), "P-RX-2 route"
(a capture with bit 2 set not used), B6.1 (every frame from P-RX-2 with bit 2 clear, the firmware's
check before each write, `INTERNAL_ERROR` if it finds it set), A3.5 "Entry" (that internal error
named); A1.12 unchanged; new T-A1-112.

## Context

HIS 80 on his/next 72c99f8b, cleared by gate review 186 (`his/80-rf-fpga.md` line 29, row 0x01 of
the FPGA command table): in byte 0 of the 0x01 configuration frame "bit 2 is most likely the
FPGA's TX enable and bit 0 its RX enable (PROBABLE, rests on disassembly of factory firmware
V1.0.1 and V2.0.1); bits 1 and 3–7: meaning not known. New firmware MUST keep bit 2 clear in every
0x01 write outside a key sequence that passed all A3 conditions; the safe-state rule of
`85-rf-control.md` stays; bit 0's effect is a radio check." The Open list (line 138) now reads
"the meaning of the flag bits in byte 0 is unknown apart from bits 2 and 0".

The spec takes byte 0 as data. Table P-1 encodes P-RX-2 per offered rate as the rate index, byte 0
(u8) and bytes 9–18, captured from the frames the factory firmware writes in receive (0060). B6.1
lets the firmware write a configuration frame only in the A3.6 safe state, because the status
byte "may hold a transmit enable" (0042), but it does not constrain the byte's value: a receive
frame is written as the stored set holds it.

fw-m4 found the firmware doing exactly that: each rate's byte 0 is taken from P-RX-2 as stored. A
calibration set with bit 2 set in a P-RX-2 entry's byte 0 (a capture taken while the factory
firmware transmitted, an entry error, a tool fault) would put the TX enable on the bus with every
DDC0 frame, in the safe state and with no key sequence, once a build can write frames. That is
what HIS 80's MUST forbids. Today no build writes a frame on the radio (P-RX-2 is not set, the bus
gate is closed, [HIS] HIS 80), and the emulator DDC0 build's simulated frame already has its
transmit enable cleared (Annex P "Emulator DDC0 build"), so nothing is exposed yet.

Every receive frame is written in the safe state (B6.1), never inside a key sequence, so HIS 80's
exception does not apply to any of them: in every frame this spec lets the firmware write from
P-RX-2, bit 2 must be 0. Whatever frame a key sequence writes, if it writes one, belongs to the
HIS key-sequence facts (P-TX-1; `analysis/m4-firmware-tx-path.md` section 3) and is outside this
decision. Bit 0 and the other bits keep their captured values: HIS 80 gives no rule for them.

## Options

### (a) Refuse it at the write: bit 2 = 0 in every P-RX-2 entry

- Annex P, Table P-1 P-RX-2: in every offered rate's entry, byte 0 bit 2 (the FPGA's TX enable,
  [HIS] HIS 80, PROBABLE) MUST be 0; an entry with it set does not decode, so `SET_CALIBRATION`
  gets status 48 and changes nothing (A1.12 item 1). Bit 0 and bits 1, 3–7 are taken as captured.
- A1.12 item 2 applies unchanged: a stored P-RX-2 with bit 2 set in any entry (written by an
  earlier build) fails the check at start, counts as not held and is logged once per start with
  its id; DDC0 is then not offered (`streams` bit 0 = 0, `STREAM_STATUS` reason 2) and the freeze
  rule is not met (0120).
- B6.1, one sentence: every configuration frame the firmware writes from P-RX-2 has byte 0 bit 2
  clear ([HIS] HIS 80; 0146). The firmware still checks it before each write (a frame with bit 2
  set is not written, an `INTERNAL_ERROR` per A3.5), so a fault between the check at the write
  and the bus stays caught.
- Annex P "P-RX-2 route": a captured frame with bit 2 set is not used for P-RX-2 (it was taken
  while the factory firmware transmitted, or is wrong).
- New T-A1 row (reference model, and the emulator DDC0 build's `hw.trace` for the bus):
  `SET_CALIBRATION` with a P-RX-2 whose entry for one offered rate has byte 0 bit 2 set gets 48
  and changes nothing; the same set with bit 2 clear and bit 0 set is accepted; a stored set with
  bit 2 set (written as an earlier build would) makes P-RX-2 not held at the next start, logged
  once with its id, DDC0 not offered with reason 2, the other entries used; no 0x01 frame with
  bit 2 set is ever written.
- Risk: none for a correct capture (receive frames have bit 2 clear by HIS 80's rule). If HIS 80's
  PROBABLE reading proves wrong on the radio, a capture with bit 2 set is refused and needs a spec
  change; that is the safe direction, and T-B6-28 confirms the frames anyway.

### (b) Accept it; the firmware clears bit 2 in every receive frame and logs it

- Annex P, Table P-1 P-RX-2: byte 0 is stored as written, and the firmware clears bit 2 in every
  frame it writes from it, logging once per start each entry it changed (A1.7).
- B6.1, the same sentence as (a) but as a transformation.
- A new T-B6 row: a set with bit 2 set is accepted; the frames on the bus have it clear; the log
  names the entry.
- Risk: the value used is not the value stored, nor the one `GET_CALIBRATION` returns. A host or
  a measurement tool sees an accepted set and no reason; the frame T-B6-28 confirmed may differ
  from the one in use. An entry that came from a transmit capture is a sign that the rest of that
  entry (bytes 9–18) may be from the wrong state too, and (b) uses it anyway.

### (c) No spec change; the firmware guard alone

- Nothing in Annex P or B6.1. The firmware masks bit 2 or refuses the frame, as its own choice
  under HIS 80's MUST.
- Risk: the rule lives only in one implementation. The reference model and the bench do not check
  it, no row tests it, a host cannot tell why a set behaves as it does, and a later build may not
  keep it. The spec would let a calibration set ask for something the HIS forbids.

## Recommendation

(a). HIS 80 now makes bit 2 a safety bit with a MUST, and every frame P-RX-2 feeds is a receive
frame written in the safe state, so a set with bit 2 set is never a valid P-RX-2: refusing it with
48 at the write tells the operator at once, as 0136 does for a P-PWR-1 that cannot be used, and
the check at start (0120) covers a set stored before. The value stored, returned and confirmed by
T-B6-28 stays the value used. The firmware's own guard before each write stays as a second line,
so (a) includes what (c) offers. (b) hides an error the operator should see and uses an entry that
may be from the wrong state.

## Cost

- (a): Table P-1 P-RX-2 (the rule), Annex P "P-RX-2 route" (one sentence), B6.1 (one sentence);
  A1.12 unchanged (the rule is a decode failure under item 1, the start check under item 2); one
  new T-A1 row; firmware: the decode check and the guard before each frame write; ctl: its P-RX-2
  encoder refuses bit 2 before sending; tb: the reference model's decode check and the row.
- (b): Table P-1, B6.1; one new T-B6 row; firmware: the mask and the log entry.
- (c): none in the spec; firmware: the guard.

## Consequences

- Applied as above ((a)). fw: the decode check of P-RX-2's byte 0 bit 2 (48 at the write, not held
  at start) and the check before each frame write, `INTERNAL_ERROR` if it finds bit 2 set. ctl: its
  P-RX-2 encoder refuses bit 2 before sending. tb: the reference model's decode check and
  T-A1-112. No frame with bit 2 set reaches the bus outside a passed key sequence, as HIS 80
  requires. Bit 0 (RX enable) and the other bits of byte 0 stay data, and F4-Q2 stays open for
  them.

## Sources

- [HIS] HIS 80 on his/next 72c99f8b (gate review 186, cited by its id): `his/80-rf-fpga.md` line 29
  (row 0x01, byte 0 bits 2 and 0, the MUST) and line 138 (the Open list's byte 0 line).
- Spec A1.12 items 1 and 2, A3.5, B6.1, Annex P Table P-1 P-RX-2, "P-RX-2 route", "Emulator DDC0
  build", T-B6-28; decisions 0042, 0060, 0094, 0096, 0119, 0120, 0136.
- fw-m4's finding that the firmware takes each rate's byte 0 from P-RX-2 as stored, relayed by the
  openg7250 session (2026-12-20).
