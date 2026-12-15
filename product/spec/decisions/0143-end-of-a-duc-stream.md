# 0143 — When a DUC stream has ended (High Priority back to the 1 ms figure)

- Status: accepted (ON8ST, 2026-12-15, (a), relayed by the openg7250 session); drafted
  2026-12-15. From fw-m4's question after 4358a9a0, relayed by the openg7250 session.
- Date: 2026-12-15
- Builds on: 0054 (B2.3 "High Priority bursts": item 2, packets at least 1 ms apart, and the
  firmware note's 2 ms bound), 0141 (B10.7 "DUC I&Q bursts": packets at least 1 ms apart, at most
  two back to back; a DUC packet every 1.25 ms at 192 ksps), 0142 (B2.3 "Beside a DUC stream":
  item 2 at 10 ms while a DUC I&Q stream runs; B10.7 "DDC0 beside a DUC stream": "beside" means
  while the owner's DUC I&Q feeds the DUC, so port 1029 is read in full; items 1 to 3), B10.7
  "DUC FIFO while unkeyed" (the owner's samples kept at most 25 ms), 4358a9a0 (the 10 ms bound on
  port 1027 beside a DUC stream; packets per DDC0 slot the firmware's choice).
- Question for ON8ST: from when does "beside a DUC stream" end, so that port 1027 is held to the
  1 ms figure again (25 ms after the owner's last DUC packet = (a))?

Applied (2026-12-15, at acceptance): B2.3 "Beside a DUC stream" items 1 to 3; B10.7 "DDC0
beside a DUC stream" a pointer; Annex X1 D35 the 25 ms; new T-B5-26.

## Context

0142 lets the firmware read port 1027 less often while a DUC stream runs (each High Priority
packet out within 10 ms of its arrival, not 2 ms), and the host SHOULD then space its High
Priority packets 10 ms apart. B2.3 says only "while a DUC I&Q stream runs on port 1029". It does
not say when a stream starts or ends. A host may stop its DUC stream (at an unkey, or at a mode
change) and go back to High Priority packets 1 ms apart; a firmware still on the 10 ms bound then
loses some of them, and no text says whose fault that is. tb has no pass criterion for the change
either way.

A running stream is not gap-free:
- At 192 ksps a packet comes every 1.25 ms (B10.7).
- A host that keeps 0141 item 3 and forms its TX signal in blocks sends a block's packets 1 ms
  apart, then waits: piHPSDR's 2048-sample block at 192 ksps (0141 Context) gives about 8.5 ms of
  packets and about 2 ms of silence per 10.67 ms; unpaced, as today, about 6 ms of silence.
- Unkeyed beside DDC0 (0142 item 2), the CH394 may drop DUC packets that are not read in time, so
  the firmware may also see gaps that the host did not make.

A rule must therefore ride out gaps of several ms, and the firmware must be able to apply it
without reading every DUC packet in full.

## Decision ((a), accepted)

1. **Start.** A DUC stream runs from the first DUC I&Q packet from the owner that arrives at port
   1029 while the owner's DUC I&Q feeds the DUC (B10.7 "DDC0 beside a DUC stream"). A packet
   counts as arrived when the firmware reads it or finds it held in the socket; a check of the
   socket's received size is enough ([CH394]).
2. **End.** It has ended 25 ms after the last such packet arrived (the depth of B10.7 "DUC FIFO
   while unkeyed", so no sample of the stream is still held), and at once when the owner's DUC I&Q
   stops feeding the DUC (B10.7 item 3: record `tx` bit 1 or bit 4 = 0, no session, keyed with the
   radio's own CW or tune carrier) or the owner changes. From then on, B2.3 items 1 and 2 hold
   unchanged (the 1 ms figure, the 2 ms bound).
3. **Host.** A host that stops its DUC stream SHOULD keep its High Priority packets at least 10 ms
   apart until 25 ms after its last DUC I&Q packet (Annex X1 host note).
4. **Spec text.** B2.3 "Beside a DUC stream" gains items 1 to 3 in short; B10.7 "DDC0 beside a DUC
   stream" points to it; Annex X1 D35 gains the host's 25 ms; a new T-B5 row: the owner streams
   DUC at 192 ksps, stops, and from 25 ms after its last packet sends 20 High Priority packets
   1 ms apart: none is lost, `hp_rx` rises by exactly 20.

## Alternatives considered

- (b) **10 ms after the last packet.** Back to the 1 ms figure sooner. 10 ms is close to an
  unpaced piHPSDR silence (about 6 ms) plus a few dropped packets unkeyed (0142 item 2), so a
  running stream may be judged ended inside a gap, and the firmware would flip between the two
  bounds. No figure in the spec to tie it to.
- (c) **For the rest of the session.** Once the owner has sent a DUC packet, the 10 ms figure holds
  until the session ends (run bit clear, owner change; B5.6). No timer, nothing to detect; but a
  host that streams DUC only while transmitting keeps the 10 ms figure for its whole session,
  which is the larger change for hosts that send High Priority packets on every change (B2.3 host
  note).
- (d) **Leave it.** No pass criterion for the change; a firmware that never returns to the 1 ms
  bound would meet the text as written, and a host that does return loses packets with no text
  saying whose fault it is.

## Recommendation

(a). 25 ms is already the spec's figure for how long a DUC sample may wait (B10.7), rides out the
gaps of a running stream with margin, and leaves a host that has stopped streaming back on the
1 ms figure soon after. The firmware needs one time of last arrival, kept from reads or socket
checks it already does.

## Cost

- Spec text: B2.3 a few lines, B10.7 one pointer, Annex X1 one line, one T-row.
- Firmware: the time of the owner's last DUC packet; the bound on port 1027 switches on it.
- Hosts: the SHOULD of item 3 (a host that waits 25 ms after its last DUC packet before going back
  to 1 ms). tb: one row. ctl: none.

## Consequences

- Applied as above. Loss of High Priority packets less than 10 ms apart within 25 ms after
  the last DUC packet is outside the figures and not judged.

## Sources

- Spec B2.3 "High Priority bursts" and "Beside a DUC stream", B5.6, B10.7 "DUC FIFO while
  unkeyed", "DUC I&Q bursts" and "DDC0 beside a DUC stream", Table B2-2, Annex X1 D34 and D35;
  decisions 0054, 0141, 0142; [CH394] (socket received-size register); fw-m4's question relayed by
  the openg7250 session (2026-12-15).
