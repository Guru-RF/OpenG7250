# 0139 — Tolerance of the High Priority status period

- Status: accepted (ON8ST, 2026-12-13, (a), relayed by the openg7250 session); drafted 2026-12-13.
  From tb's question on B9.4, relayed
  by the openg7250 session for ON8ST; draft by this session the same day.
- Date: 2026-12-13
- Builds on: B9.4 (High Priority status every 50 ms, every 1 ms while transmitting, immediately on
  an input change, immediate sends at most one per 1 ms; "immediately" = within 5 ms, B8.4),
  0006 (Decision, Consequences: 1 ms revisited if too costly), 0020 §26 (`status_rates`),
  Table B2-2 and "High Priority bursts" (0054: one 1444-byte transfer over the CH394 SPI takes about
  0.7 ms at the clock known to work, P-NET-1), `analysis/ch394-network-budget.md`; Annex X3
  T-B9-01.
- Question for ON8ST: may the status period be bounded by a mean over a window plus a cap on each
  gap, with the values below (yes = (a))?

Applied (2026-12-13, at acceptance): B9.4, the High Priority status bullet gains the tolerance
(items 1 to 3, measured on the wire); `status_rates` unchanged (nominal); T-B9-01 is judged
against it. Scope: the status packet only, as drafted (ON8ST).

## Context

B9.4 gives the status period (50 ms, 1 ms while transmitting) but no tolerance. A period without
a tolerance cannot be judged: a schedule kept to the microsecond still shows gaps on both sides of
the nominal value. On the emulator tb measured a median gap of 1.000 ms keyed, about half the gaps
just over 1 ms, and 51.013 ms unkeyed; the bench now applies its own margin (keyed every gap at
most 1.1 ms, unkeyed at most 51.002 ms), which the spec does not give. `status_rates` reports the
nominal periods only (0020 §26).

What a host uses the status for: power and supply readings, the input bits (PTT, dot, dash, PLL,
ADC overload), byte 30's loss and underrun bits. The input bits already have their own bound
(immediately, within 5 ms of the change, B9.4); the period matters for meters and for noticing a
silent radio. No known [P2] host times anything to the microsecond on this packet.

What the firmware can hold: a drift-free schedule (absolute deadlines) holds the mean exactly. The
gap is set by the SPI to the CH394: a status packet (60 bytes) queued behind one 1444-byte
transfer waits up to about 0.7 ms at the clock that works (P-NET-1, "High Priority bursts"); while
keyed, DUC0 I&Q reads (one packet per 1.24 ms at 192 ksps, Table B2-2) and DDC0 writes share that
bus. So a keyed gap of 1 ms + 0.7 ms is normal, and only a cap with that room can be held without
a faster SPI clock.

## Decision ((a), accepted)

1. **Mean.** The periodic status packets keep the nominal period as a mean: while transmitting,
   any 100 consecutive periodic gaps sum to 100 ms ± 1 % (99–101 ms); not transmitting, any 20
   consecutive periodic gaps sum to 1 s ± 2 % (0.98–1.02 s). Immediate sends (input change) are
   extra packets and are not counted in the mean.
2. **Cap per gap.** No gap between two consecutive status packets is longer than the period plus
   1 ms while transmitting (2 ms) and the period plus 5 ms, the "immediately" bound of B8.4, when
   not transmitting (55 ms). There is no lower bound on a gap: a late packet may be followed by an
   on-time one, and the one-per-1-ms limit binds only the immediate sends.
3. **Changes of state.** The first status packet after the key comes within 2 ms of it, and the
   1 ms rules apply from it; after the unkey the 50 ms rules apply from the first packet after
   it. A window that spans a key or an unkey is not judged for the mean.
4. **Where.** On the wire at the radio's Ethernet port (the bench's capture time stamps; the
   bench's own capture jitter is the bench's to state).
5. **Firmware note (informative).** A drift-free schedule holds item 1; item 2 needs the status
   packet to go out at the next SPI transfer boundary, ahead of queued DDC0 packets.
6. **Spec text:** B9.4, the high-priority bullet gains items 1 to 3 in one sentence each;
   `status_rates` unchanged (nominal); T-B9-01 judged against items 1 to 3.

## Alternatives considered

- (b) **Per-gap bounds only** (for example 0.9–1.1 ms keyed, 49–51 ms unkeyed): simple for a host,
  but not holdable at the SPI clock that works (one queued transfer is 0.7 ms), and it fails a
  schedule that is right on average.
- (c) **Mean only:** holdable, but a host gets no bound on a single gap; a 20 ms stall while keyed
  would pass.
- (d) **Leave it:** the bench keeps its own margins (1.1 ms, 51.002 ms), which the spec does not
  give and which may fail a correct firmware at the SPI clock that works (about 17 MHz, P-NET-1).

## Recommendation

(a). It states what a host can rely on (a mean as the nominal value, and no gap above 2 ms keyed or
55 ms unkeyed), gives the firmware room for one SPI transfer, and makes T-B9-01 judgeable with the
spec's numbers instead of the bench's. tb's proposed values are kept; the keyed cap is 2 ms
(period plus 1 ms) and the unkeyed cap is period plus B8.4's 5 ms, so both have a stated basis.

## Scope question for ON8ST

The same gap exists for the register-map rates of B9.4 (fast registers every 10 ms while
transmitting, the 1 s snapshot) and the wideband 20 frames/s (B6.10). A follow-up may give them
the same shape (mean ± 2 %, cap period plus 5 ms); this draft covers the status packet only.
ON8ST kept it to the status packet (2026-12-13).

## Cost

- Spec text: B9.4, three sentences; T-B9-01, one clause.
- Firmware: a drift-free schedule and the status packet first at the next SPI transfer boundary.
- tb: T-B9-01 judged against items 1 to 3 instead of the bench margins. ctl: none.

## Consequences

- Applied as above. tb judges T-B9-01 against B9.4's tolerance instead of the bench margins;
  fw: a drift-free schedule and the status packet first at the next SPI transfer boundary.

## Sources

- Spec B9.4, B8.4, Table B2-2 and "High Priority bursts" (0054), B6.10, record `status_rates`
  (0020 §26), T-B9-01; decisions 0006, 0054; `analysis/ch394-network-budget.md`; P-NET-1; tb's
  emulator measurement relayed by the openg7250 session (2026-12-13).
