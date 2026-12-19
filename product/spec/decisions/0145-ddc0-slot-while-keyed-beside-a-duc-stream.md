# 0145 — A DDC0 slot while keyed beside a DUC stream

- Status: accepted (ON8ST, 2026-12-19, (c) with N = 5 ms, relayed by the openg7250 session);
  proposed 2026-12-19. From fw-m4's proposal 4b after the emulator's proving run on fw 3e99a61f,
  relayed by the openg7250 session; draft by this session the same day.
- Date: 2026-12-19
- Builds on: 0142 item 1 (keyed beside a DUC stream, DDC0 runs only up to record
  `ddc0_keyed_max`, a planned pause above it, reason 15) and item 2 (from the first step of the key
  sequence on, the reads of port 1029 come first), B10.7 "DDC0 beside a DUC stream" and "DUC I&Q
  bursts" (0141: on port 1029, without loss, two packets back to back and any sequence at least
  1 ms apart, keyed), B10.7 "DUC FIFO while unkeyed" (keyed, the FIFO holds what the host sends up
  to its capacity, pending hardware P-TIM-2), B10.5 (a DUC underflow longer than the underrun time
  unkeys, `TX_STATE` reason 3, status byte 30 bit [2]), B11.7 and Table M-6 (`rx_lost`, byte 30
  bit [0] for a loss the radio did not intend), B4.8 `ddc0_keyed_max` (0 until a run on the
  emulator keying and DDC0 build shows 48 ksps keyed without loss and within the 2 ms bounds),
  T-B10-55, T-B10-56, T-B10-57.
- Question for ON8ST: while keyed beside a DUC stream, may DDC0 at a rate up to `ddc0_keyed_max`
  take a slot ahead of port 1029, and if so, on what condition ((a) always, (b) never, (c) only
  while the DUC FIFO holds at least N ms)?

Applied (2026-12-19, at acceptance of (c), N = 5 ms): B10.7 "DDC0 beside a DUC stream" item 1 (the
bounded slot; a loss while DDC0 waits is unintended) and item 2 (a pointer); T-B10-55 a second half
at or below `ddc0_keyed_max`, with no DUC underflow; T-B10-56 a reading note; new T-B10-58 (the
FIFO kept below 5 ms). The 1.74 ms finding stands as recorded in Context: the image's per-packet
cost is fw-m4's to bring below the packet period, under (c) as under every option.

## Context

In the emulator's proving run on fw 3e99a61f (emulator keying and DDC0 build), keyed beside a DUC
stream at 192 ksps, the image's handling of one DUC I&Q packet on port 1029 took about 1.74 ms,
against one packet every 1.25 ms (B10.7). Port 1029 therefore never drains. Under 0142 item 2
("1029 first") the firmware gives DDC0 a slot only after a check that found 1029 empty, so DDC0
never runs while keyed, even at 48 ksps with `ddc0_keyed_max` 48 (the combined build's value
under test, Annex P). The run that would set `ddc0_keyed_max` to 48 cannot pass.

fw-m4's proposal 4b: cap the reads of 1029 per pass, and give DDC0 a slot at least once per DDC0
packet period while keyed, up to `ddc0_keyed_max`, accepting that the DUC may then underflow.

**One fact comes before the options.** At 1.74 ms per packet against 1.25 ms between packets, the
image cannot keep up with a DUC stream at 192 ksps keyed even with DDC0 off: it takes about 72 %
of the packets (1.25 / 1.74), the CH394 drops the rest (`gap_1029`), and the DUC underflows about
a quarter of the time, so B10.5 unkeys with reason 3 once an underflow lasts the underrun time.
That already breaks 0141 item 2 (a sequence 1 ms apart, keyed, without loss) and T-B10-54. 0142
measured the bus share of one DUC packet at about 815 µs (about 65 % at 192 ksps), so most of the
1.74 ms is the image's own handling, which 0142 left to the firmware ("The image"), not the spec.
None of the options below repairs that; each says what it gives once the per-packet cost is
below the packet period.

**Budget**, at DDC0 48 ksps (238 samples per packet, one every 4.96 ms) and DUC 192 ksps (about
3.97 packets per DDC0 period), with *c* the cost of one DUC packet and *d* that of one DDC0
packet, both bus and handling: DDC0 fits keyed only if 3.97 *c* + *d* ≤ 4.96 ms with margin for
High Priority, status and telemetry (0142 item 4: about 13 %). At 0142's bus figures (*c* = *d* ≈
0.815 ms) that is about 4.05 ms, about 82 %, which fits; at *c* = 1.74 ms it is about 6.9 ms
before DDC0, which does not.

## Options

### (a) fw-m4's 4b as stated

While keyed beside a DUC stream with DDC0 at a rate up to `ddc0_keyed_max`, the firmware caps the
reads of port 1029 per pass and gives DDC0 a slot at least once per DDC0 packet period, whatever
the DUC FIFO holds. A DUC underflow it causes is an underflow as B10.5 says (byte 30 bit [2], the
zeros, the unkey after the underrun time).

- **B10.7:** item 1 gains the DDC0 slot; item 2's "the reads of port 1029 come first" holds only
  above `ddc0_keyed_max`; "DUC I&Q bursts" holds keyed only while DDC0 does not run, so 0141's
  figures no longer bind keyed beside DDC0 at or below `ddc0_keyed_max`.
- **Rows:** T-B10-55 unchanged above `ddc0_keyed_max`; a new half at or below it: DDC0 runs keyed
  without a skip and with `rx_lost` unchanged, and DUC underflow and `gap_1029` are allowed.
  T-B10-56's keyed half ("at the key the reads of port 1029 come first ... no DUC0 underflow")
  holds only above `ddc0_keyed_max`. T-B10-57 unchanged (the DUC I&Q is discarded anyway). The
  run that sets `ddc0_keyed_max` to 48 is judged on DDC0 alone.
- **Risk:** the transmitted signal pays for reception. Any underflow puts zeros into the DUC, a
  gap in the RF (B10.5); one longer than the underrun time unkeys, so with DDC0 on, a
  transmission may end by itself (reason 3) and a host cannot tell that from its own late I&Q.
  At *c* = 1.74 ms the DUC already underflows; DDC0's slot makes it worse. It turns a reception
  feature into a transmit fault, which is the wrong way round for a transmitter.

### (b) Keep 0142 item 2; DDC0 keyed does not run on this hardware for now

No spec change. While keyed beside a DUC stream, 1029 comes first, and DDC0 runs only in a slot
after a check that found 1029 empty. `ddc0_keyed_max` stays 0 until a run passes; if the image
never drains 1029 at this clock, it stays 0 for good, and DDC0 pauses at every rate while keyed
(reason 15, a planned pause).

- **B10.7:** unchanged. **Rows:** T-B10-55, -56, -57 unchanged; the 48 ksps run is not run (or
  fails) and `ddc0_keyed_max` stays 0, as B4.8 already allows.
- **Risk:** no reception while keyed beside a DUC stream, at any rate, on this clock. Most hosts
  mute or ignore reception while keyed (0142 Recommendation), but full-duplex monitoring of the own
  signal is lost. A faster clock (P-NET-1) or a cheaper DUC path may later free the slot without a
  new decision. It does not by itself fix the DUC stream's own losses at 1.74 ms.

### (c) Bounded: the DDC0 slot only while the DUC FIFO holds at least N ms

As (a), but the firmware takes the DDC0 slot ahead of 1029 only while the DUC FIFO holds at least
N ms of samples, and only where the slot does not break 0141's read bound on 1029 (the socket read
at least every 2 ms keyed, B10.7 firmware note). N covers the longest DDC0 slot plus one DUC
packet period, so the FIFO cannot run empty because of DDC0. Proposed N = 5 ms (a DDC0 slot of
about one packet read, under 1 ms, plus 1.25 ms, with margin; below the FIFO's keyed capacity,
P-TIM-2). ON8ST fixed N at 5 ms at acceptance. Where the condition does not hold, DDC0 waits; a DDC0
sample lost while it waits at a rate up to `ddc0_keyed_max` is a loss the radio did not intend
(`rx_lost`, byte 30 bit [0], B11.7), because the host was told that rate runs keyed.

- **B10.7:** item 1 gains the bounded slot (at most one DDC0 packet per slot, only with the FIFO
  at N ms or more and within 0141's bound); item 2's "1029 first" stays the rule otherwise; "DUC
  I&Q bursts" holds keyed unchanged. B4.8: `ddc0_keyed_max` is set to 48 only once a run shows
  DDC0 at 48 without loss under this rule, as now.
- **Rows:** T-B10-55 gains a half at or below `ddc0_keyed_max`: DDC0 runs keyed without a skip,
  `rx_lost` unchanged, and DUC0 shows no underflow and `gap_1029` does not rise; T-B10-56's keyed
  half unchanged (no DUC0 underflow), with "the reads of port 1029 come first" read as "except the
  bounded DDC0 slot"; T-B10-57 unchanged. A new row could force the FIFO below N (a host that
  sends late) and check that DDC0 then waits and the DUC does not underflow because of it.
- **Risk:** DDC0 runs keyed only where the DUC has slack. At *c* = 1.74 ms the FIFO never reaches
  N, so on this image (c) gives the same as (b): no DDC0 keyed. Once the image's cost per packet
  is below the period with room for DDC0 (the budget above), DDC0 at 48 runs and the DUC is never
  starved by it. Cost: one FIFO-level check per pass in the firmware, and the value of N.

## Recommendation

(c), accepted by ON8ST with N = 5 ms. It keeps the order 0142 chose (the transmit stream before reception) as a guarantee, not a
preference: DDC0 may use the DUC's slack but never its samples, so no transmission is cut or
gapped for a receive feature, and 0141's figures keep binding while keyed. It lets DDC0 run keyed
as soon as the image is fast enough, without a further decision, and the existing route for
`ddc0_keyed_max` (a passing run, else 0) stays as it is. On today's image it behaves as (b), which
is honest: the measured 1.74 ms per DUC packet is the problem to fix first (fw-m4), and with it
the DUC stream's own losses, which no option here removes.

(a) is not recommended: it trades transmit integrity for reception, and an underflow longer than
the underrun time ends the transmission. (b) is the fallback if ON8ST prefers no change now; (c)
can follow later without changing (b)'s rows.

## Cost

- (a): B10.7 items 1 and 2 and "DUC I&Q bursts"; T-B10-55 and -56; firmware: the cap and the slot.
- (b): none in the spec; `ddc0_keyed_max` 0; reception keyed beside DUC lost on this clock.
- (c): B10.7 item 1 (the bounded slot, N), item 2 a pointer; B11.7 and Table M-6 unchanged (a
  loss while DDC0 waits is an unintended loss, as now); T-B10-55 a new half, T-B10-56 a reading
  note, possibly one new row; firmware: the FIFO-level check and the slot. For every option, fw-m4
  separately brings the image's DUC handling below 1.25 ms per packet at 192 ksps (0141, T-B10-54).

## Consequences

- Applied as above ((c), N = 5 ms). fw: the FIFO-level check (5 ms) and the bounded slot within
  0141's read bound; separately, the DUC handling below 1.25 ms per packet at 192 ksps (0141,
  T-B10-54), without which DDC0 does not run keyed. tb: T-B10-55's second half, T-B10-56's note,
  T-B10-58. The 48 ksps run on the emulator keying and DDC0 build is judged under this rule.

## Sources

- Spec B4.8, B10.5, B10.7 ("DUC I&Q bursts", "DDC0 beside a DUC stream", "DUC FIFO while
  unkeyed"), B11.7, Table M-6, Annex P "Emulator keying and DDC0 build", T-B10-54 to T-B10-57;
  decisions 0141, 0142; the emulator's proving run on fw 3e99a61f and fw-m4's proposal 4b, relayed
  by the openg7250 session (2026-12-19).
