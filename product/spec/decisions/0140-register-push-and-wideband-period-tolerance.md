# 0140 — Tolerance of the register-map push periods and the wideband frame period

- Status: accepted (ON8ST, 2026-12-14, (a), relayed by the openg7250 session); drafted
  2026-12-13. The scope question 0139 left open,
  relayed by the openg7250 session for ON8ST; draft by this session the same day.
- Date: 2026-12-13
- Builds on: 0139 (the High Priority status tolerance: a mean over a window plus a cap per gap,
  on the wire); B9.4 (register map: event registers immediately on change, at most one packet per
  1 ms; fast registers every 10 ms while transmitting, otherwise with the snapshot; a snapshot of
  all telemetry registers every 1 s in one memory-mapped packet; "immediately" = within 5 ms,
  B8.4), record `tlm_rates` (1000, 10, 1; 0020 §26); B6.10 (wideband: 8 packets of 1028 bytes per
  frame, one frame every 50 ms, the processor hands packets on as space frees), `wb_frame`;
  B11.7 (a packet that cannot be handed to the CH394 in time is dropped whole, byte 30 bit [0]);
  "High Priority bursts" (0054: one 1444-byte SPI transfer takes about 0.7 ms at the clock that
  works, P-NET-1); Annex X3 T-B9-05, T-B6-21.
- Question for ON8ST: may the fast-register period, the snapshot period and the wideband frame
  period be bounded in the same shape as 0139, with the values below (yes = (a))?

Applied (2026-12-14, at acceptance): B9.4, the register-map bullet gains items 1 and 2 (fast
registers, snapshot; event pushes out of scope); B6.10 gains items 3 and 4 (wideband frames, and
drops under B11.7, the stream B11.7 drops); `tlm_rates` and `wb_frame` unchanged (nominal);
T-B9-05 and T-B6-21 are judged against them.

## Context

0139 gave the High Priority status period a tolerance and left the other periodic streams out.
B9.4 and B6.10 state three more periods without one: fast registers every 10 ms while
transmitting, the snapshot every 1 s, and a wideband frame every 50 ms. As for the status
packet, a period without a tolerance cannot be judged; T-B9-05 and T-B6-21 would again need the
bench's own margins. Event pushes and analogue pushes on change already have a bound
("immediately", within 5 ms, at most one per 1 ms) and need nothing here.

What a host uses them for: fast registers for meters while keyed (SWR, PA temperature, the limit
state; the safety acts in the radio, not in the host, A3); the snapshot to fill in and refresh
every telemetry value; wideband for a spectrum display of ADC0. None of these is a control loop on
the host; a host needs a stated rate and a bound on how long it can see nothing.

What the firmware can hold: a drift-free schedule holds each mean. The gaps share the one SPI bus
to the CH394 with DDC0, DUC0 I&Q and the status packet, which 0139 puts first at the next transfer
boundary. A wideband frame is 8 × 1028 bytes, about 4 ms of SPI at the clock that works (about
17 MHz, P-NET-1; scaled from "High Priority bursts"), and B6.10 already lets the processor spread a frame's
packets as buffer space frees. A cap of the period plus B8.4's 5 ms gives room for a few
transfers ahead of a packet; a per-packet bound inside a wideband frame would not.

## Decision ((a), accepted)

1. **Fast registers** (while transmitting): any 100 consecutive periodic gaps between packets that
   carry them sum to 1 s ± 2 %; no gap is longer than 15 ms (the period plus 5 ms). The first such
   packet after the key comes within 15 ms of it; after the unkey they go with the snapshot. A
   window that spans a key or an unkey is not judged for the mean.
2. **Snapshot:** any 10 consecutive gaps sum to 10 s ± 2 %; no gap is longer than 1.005 s (the
   period plus 5 ms). Event and on-change pushes are extra packets and not counted in 1 or 2.
3. **Wideband frames** (while wideband runs): the frame period is measured at each frame's first
   packet (sequence number 0). Any 20 consecutive frame gaps sum to 1 s ± 2 %; no frame gap is
   longer than 55 ms. A frame's 8 packets go out in order, and its last (sequence number 7)
   before the next frame's first; there is no bound on the spacing of packets inside a frame
   (B6.10). The first frame after the enable takes effect comes within 55 ms of it.
4. **Drops.** A packet or frame dropped under B11.7 (byte 30 bit [0] set, the missing sequence
   numbers showing it) does not break the cap: a gap that spans a drop is not judged against it,
   and the mean is judged on windows without a drop. A drop is a counted loss, not a schedule
   fault.
5. **Where.** On the wire at the radio's Ethernet port, as 0139.
6. **Spec text:** B9.4, the register-map bullet gains items 1, 2 and 4, one sentence each; B6.10,
   item 3 and 4; `tlm_rates` and `wb_frame` unchanged (nominal); T-B9-05 and T-B6-21 judged
   against them.

## Alternatives considered

- (b) **Caps only** (15 ms, 1.005 s, 55 ms): bounds what a host can miss, but a schedule that
  drifts slow (for example 10.4 ms per fast packet) passes; the stated rate is then not the rate.
- (c) **Means only:** holdable, but a host gets no bound on a single gap; a 200 ms stall of the
  fast registers while keyed would pass.
- (d) **A per-packet bound inside a wideband frame** (for example 8 packets within 10 ms): gives a
  host a tighter frame, but at the SPI clock that works (about 17 MHz, P-NET-1) a frame alone is about 4 ms of bus, and
  keyed DDC0 and DUC0 traffic comes first; it would contradict B6.10's "as space frees".
- (e) **Leave it:** the bench keeps its own margins for T-B9-05 and T-B6-21, as 0139 found for
  T-B9-01.

## Recommendation

(a). It is 0139's shape with 0139's basis for the cap (the period plus B8.4's 5 ms, as 0139's
unkeyed cap), the same ± 2 % mean as 0139's unkeyed window, and it adds only what these streams
need: a frame measured at its first packet, and drops under B11.7 excused as counted losses.

## Cost

- Spec text: B9.4 three sentences, B6.10 two; T-B9-05 and T-B6-21 one clause each.
- Firmware: drift-free schedules for the three periods (the status schedule of 0139 already is
  one); no new priority beyond 0139's.
- tb: T-B9-05 and T-B6-21 judged against items 1 to 4. ctl: none.

## Consequences

- Applied as above. tb judges T-B9-05 and T-B6-21 against the tolerance instead of the bench's
  margins; fw: drift-free schedules for the three periods.

## Sources

- Spec B9.4, B8.4, B6.10, B11.7, record `tlm_rates` and `wb_frame` (0020 §26), "High Priority
  bursts" (0054), T-B9-05, T-B6-21; decisions 0004 point 4, 0006, 0139; P-NET-1; the openg7250
  session's relay of 0139's scope question (2026-12-13).
