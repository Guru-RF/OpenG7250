# 0130 — RX loss counters in `GET_STATS`

- Status: accepted (ON8ST, 2026-12-09, "akkoord met al je voorstellen": (a), relayed by the
  openg7250 session); proposed 2026-12-08. From fw-m4's question (N1 of fw-m2's review of the
  DRDY detector), relayed by the openg7250 session; reading by this session the same day.
- Date: 2026-12-08
- Builds on: B11.7 (RX overruns and losses before packing, the estimate for a loss of unknown
  length), 0074 and Table M-6 (the counters of `GET_STATS`), 0080 (Table M-6's fixed list),
  0005 and A3.5 "Reporting" (the P2 High Priority status packet stays standard), A1.7 (logs);
  [HIS] HIS 80 F4-Q6 (a late read of the sample-ready signal is a loss of unknown length).
- Question for ON8ST: may a host see how often the radio lost DDC0 samples, and how often a late
  sample-ready read was the cause, as two new `GET_STATS` counters (yes = (a))?

Applied (2026-12-09, at acceptance, 6e2c58d): Table M-6 `rx_lost` and `rx_late` (48 names), a
pointer in B11.7, test T-B11-18. Since then: `rx_lost` counts every unintended DDC0 packet loss
with byte 30 bit [0], the full CH394Q buffer's included (f63c927).

## Context

B11.7 tells a host that a loss happened (byte 30 bit [0]) and how large it was (the gap in the
sequence numbers). It gives no running count, and nothing tells a host the cause. fw now counts
its late services of the sample-ready signal (`rx::late_services()`); each is a loss of unknown
length (HIS 80 F4-Q6), counted by estimate under B11.7. fw-m4 asks where a host may see that
count, and suggests a register or a log record.

The places the spec has:
- High Priority status: stays standard (0005; A3.5 "Reporting"). A field there is ruled out.
- A register of Table B8-2: possible, but a register is for state a host acts on, pushed on
  change; a loss count is a diagnostic.
- A log record (A1.7): a record per loss could fill the ring at a high loss rate, and pushes out
  the entries that matter (faults, starts).
- `GET_STATS` (Table M-6, 0074): the spec's place for diagnostic counts, read on demand by the
  management channel, already holding drops per port and the FIFO drops of DUC I&Q
  (`duc_fifo_drop`). Its list is fixed (0080: every name listed, in order), so a new name is a
  spec change.

## Decision ((a), accepted 2026-12-09)

1. Table M-6 gains two counters, after `duc_fifo_drop`:
   - `rx_lost`: DDC0 packets skipped in the sequence numbers by B11.7's loss rule (a counted or an
     estimated loss, byte 30 bit [0] set), not the skips at a host's command;
   - `rx_late`: late services of the sample-ready signal, each a loss of unknown length counted by
     estimate (HIS 80 F4-Q6).
   Both start at 0 at every start, like the other counters of the table. 46 names become 48.
2. No High Priority field, no register, no log record per loss. A summary log line is not asked.
3. A test: with a forced RX overrun and a forced late read on the emulator, `rx_lost` rises by the
   packets skipped and `rx_late` by the late reads; a retune or rate change while running raises
   neither (B11.7, T-B11-05, T-B11-17).

Note (2026-12-10, fw-m4's question on 78623d8f): "B11.7's loss rule" in item 1 covers both of
B11.7's unintended RX losses that set byte 30 bit [0]: a DDC0 packet dropped whole at a full
CH394Q transmit buffer, and the skip for samples lost before packing. `rx_lost` counts the packets
of both; Table M-6's row says so.

## Alternatives considered

- (b) A register in Table B8-2, read and pushed on change: heavier, and a push per loss adds
  traffic exactly when the radio is short of time.
- (c) A log record per late read, or a summary line per minute: the first can flood the ring; the
  second is less exact than a counter and needs its own format.
- (d) Nowhere: the firmware keeps the count for its own host tests and its debug port; a host
  sees the losses only as byte 30 bit [0] and the gaps.

## Cost

- Spec text: Table M-6 (two rows, the count 48), B11.7 (a pointer), a new test id in Annex X3.
- Firmware: two counters in `GET_STATS`, one of them `rx::late_services()`.
- ctl: the two names in its `GET_STATS` reading; tb and emu: the test and the forced late read.

## Consequences

- Applied as above: `GET_STATS` lists 48 names; the count is visible to a host.

## Sources

- Spec B11.7, Table M-6, A3.5 "Reporting", A1.7; decisions 0005, 0074, 0080; [HIS] HIS 80 F4-Q6
  (as relayed); fw-m4's question relayed by the openg7250 session (2026-12-08).
