# 0148 — DDC0 waiting keyed below the DUC margin: loss or pause

- Status: accepted (ON8ST, 2026-12-22, (c), relayed by the openg7250 session); proposed
  2026-12-21. From fw-m4's reading of emu's keyed PC profile (indicative; emu to confirm the
  split), relayed by the openg7250 session ("keyed 48": DDC0 at 48 ksps beside the owner's DUC
  stream at 192 ksps); draft by this session the same day.
- Date: 2026-12-21
- Builds on: 0141 (the DUC read bound), 0142 (the keyed pause, reason 15, `ddc0_keyed_max`), 0144
  (reason 16), 0145 (c) with N = 5 ms (the bounded DDC0 slot; a loss while DDC0 waits is an
  unintended loss); B4.8, B10.7 "DDC0 beside a DUC stream" item 1, B11.7, Table B8-3 (stream
  reasons), Table M-6 (`rx_lost`, `rx_late`); T-B10-55, T-B10-58, T-B6-09.
- Question for ON8ST: keyed beside the owner's DUC stream, with DDC0 at a rate up to
  `ddc0_keyed_max` (48 ksps) and the DUC FIFO below the slot's 5 ms margin, may DDC0 stop its
  reader as a planned pause instead of reading samples it can never send and counting them as
  lost; and if so, is the pause shown as reason 15 or as a new reason (yes = (b) or (c))?

Applied (2026-12-22, at acceptance of (c)): B10.7 "DDC0 beside a DUC stream" item 1 (the pause
after one DDC0 packet period without a slot, reason 17, the exit at the next slot), Table B8-3
(reason 17 "I&Q not far enough ahead", after 15 and before 16 in the order), B4.8 `ddc0_keyed_max`
(with the host's I&Q at least 5 ms ahead), D35; T-B10-58 and T-B6-09. The rate limit on
`STREAM_STATUS` changes sketched under "Entry and exit" is not applied: the register's event
path stays as it is. The `rx_lost` or `rx_late` question of the Context no longer arises for this
case (the pause is no loss). Worded the same day after fw-m4's reading (relayed by the openg7250
session): the exit is not "the next slot", which a stopped reader never reaches (a slot needs a
DDC0 packet's samples read), but the DUC FIFO back at the 5 ms margin, the unkey or the DUC
stream's end; the skip at the end is that of the reason 15 pause (the packets the time without
reading would have filled, at least one, no byte 30 bit [0], neither `rx_lost` nor `rx_late`).

## Context

B10.7 item 1 (0145 (c)): at a rate up to `ddc0_keyed_max`, the firmware takes a DDC0 slot ahead of
port 1029 while keyed only when the DUC FIFO holds at least 5 ms; otherwise DDC0 waits, and "a
DDC0 sample lost while DDC0 waits at such a rate is a loss the radio did not intend: byte 30 bit
[0] and `rx_lost` (B11.7; Table M-6), not a planned pause and not reason 15". 0145 gives the
reason: the host was told, by `ddc0_keyed_max`, that the rate runs keyed. T-B10-58 judges exactly
this case (FIFO below 5 ms: losses as skips with byte 30 bit [0] and `rx_lost`, never reason 15).

fw-m4's finding (relayed; indicative): keyed beside the owner's DUC stream with DDC0 at 48 ksps,
the sample-ready (DRDY) service and the FPGA bus reads take about 35 % of the processor, while
DDC0 sends nothing, because the FIFO never reaches 5 ms ahead in that run; every sample read is
dropped and reported as unintended loss. The FIFO reaches 5 ms only when the host sends its I&Q
far enough ahead (T-B10-58's second run: at least 10 ms ahead); a host that sends at the nominal
rate, close to real time, keeps it below the margin for the whole transmission.

What the text allows today:

- A pause shown as reason 15, with skips without byte 30 bit [0] and outside `rx_lost`: **no**.
  Item 1 excludes it in words, T-B10-58 tests against it, and 0145 chose loss on purpose. It needs
  a decision.
- Stopping the reader while DDC0 waits, with the loss still reported as loss: **yes, in this
  session's reading**. B10.7 does not require the samples to be read while DDC0 waits, only that
  what is lost be reported; B11.7 lets the radio estimate a loss it cannot count (the time since
  the last sample read over the nominal period, rounded up; the skip at least one packet, byte 30
  bit [0], `rx_lost`). So most of the processor time can be freed without a decision, with no
  change the host can see. One point is unclear: Table M-6 counts "late services of the
  sample-ready signal" in `rx_late`; whether a reader stopped on purpose counts there too is not
  said. This draft reads it as `rx_lost` only (the stop is the firmware's choice, not a late
  service) and asks that it be fixed with whichever option is chosen.

## Options

### (a) Read and drop, as now (no change)

- The firmware reads DDC0's samples while it waits and drops those it cannot send; each loss is a
  skip with byte 30 bit [0] and counts in `rx_lost`; `STREAM_STATUS` DDC0 reads running.
- The processor time can still be freed by stopping the reader and estimating the loss (Context);
  the host sees the same.
- Host-visible: a host that does not keep 5 ms of I&Q ahead sees DDC0 lose every packet while
  keyed, as unintended loss, with nothing telling it why. Rows: none change.

### (b) A planned pause, shown as reason 15

- While keyed beside the owner's DUC stream at a rate up to `ddc0_keyed_max`, whenever DDC0 waits
  for the margin (entry and exit below), DDC0 stops its reader as a planned pause of B11.7: skips
  without byte 30 bit [0], counted in neither `rx_lost` nor `rx_late`, `STREAM_STATUS` DDC0
  reason 15 for the time, as above `ddc0_keyed_max`.
- Host-visible: no loss reported; reason 15 says "paused while keyed beside a DUC stream", the
  same as for a rate above the field, so a host cannot tell "your rate is too high" from "your
  I&Q is not far enough ahead"; a host that lowers its rate on reason 15 gains nothing.
- `ddc0_keyed_max` keeps its value but weakens in meaning: "runs keyed if the host keeps 5 ms
  ahead", not "runs keyed".

### (c) A planned pause, shown as a new reason 17 (recommended)

- As (b), with `STREAM_STATUS` DDC0 reason 17 "waits for the DUC margin while keyed (DDC0 only;
  B10.7 item 1; 0148)", placed after 15 and before 16 in the Table B8-3 order.
- Host-visible: no loss reported; the reason tells the host what to change (send its I&Q at least
  5 ms ahead, B10.7), and reason 15 keeps its meaning. A host that does not know 17 sees DDC0
  not running with a reason it cannot name; B4.10 has no rule for an unknown code value (its rules
  cover fields and bits), and reasons 15 and 16 were added the same way (0142, 0144).
- `ddc0_keyed_max` reads as in (b); B4.8's text says so.

### Entry and exit (for (b) and (c))

- Proposed: the pause starts when DDC0 has waited one DDC0 packet period at its rate without a
  slot (so a short wait inside one packet stays a wait, not a pause); it ends at the first slot
  the 5 ms rule allows, from which DDC0 reads and sends again. The pause's first and last
  samples are discarded as at any stop (B11.7): no partial packet, consecutive numbers still mean
  contiguous samples. `STREAM_STATUS` changes at most once per 100 ms per direction (fw-m4 to
  confirm what the event path allows); a pause shorter than that may stay invisible in
  `STREAM_STATUS` but is still no loss.
- The 5 ms rule itself, 0141's read bound and "DDC0 never causes a DUC underflow" are unchanged.

## Recommendation

(c). The processor time can be freed under any option (Context), so the choice is only what the
host is told. Reporting a wait the host can end by sending earlier as an unintended loss (a) makes
a healthy radio look faulty and gives no hint; reason 15 (b) gives the wrong hint. A distinct
reason costs one code and one place in the order. If ON8ST prefers no new reason now, (a) with the
reader stopped (the loss estimated, `rx_lost` only) keeps 0145 as accepted and frees the same time.

## Cost

- (a): none in the spec; at most an editorial line that a reader stopped while DDC0 waits counts
  in `rx_lost`, not `rx_late` (Table M-6). fw: stop the reader while waiting, estimate the loss.
- (b): B10.7 item 1 (the wait becomes a planned pause, entry and exit), B4.8 (the field's
  meaning), Table M-6 unchanged in substance; D35; rows below.
- (c): as (b), plus Table B8-3 (reason 17 and its place in the order), register map regenerated.
- fw (b), (c): the pause entry and exit, the reason; tb: the rows and the model; emu: none beyond
  the DDC0 build.

## Test rows touched

- T-B10-58 (the FIFO below 5 ms): (a) unchanged; (b) the skips without byte 30 bit [0], `rx_lost`
  and `rx_late` unchanged, reason 15 while paused; (c) the same with reason 17; the second run (I&Q
  at least 10 ms ahead, DDC0 keyed without loss) unchanged in all.
- T-B10-55's second half (at or below the field, I&Q 10 ms ahead): unchanged; with (b) or (c), no
  pause in it.
- T-B6-09 (keyed at a rate up to the field without loss): unchanged in (a); in (b) and (c) "with
  the host's I&Q at least 5 ms ahead" added.
- T-B4-12 (`ddc0_keyed_max`): unchanged.
- With (c), a Table B8-3 check of the order with 17 (in T-B10-58 or a new case of it).

## Consequences

- Accepted (c), applied as above.
- Under any option fw-m4 may stop the DDC0 reader while it waits keyed and estimate the loss, as
  B11.7 allows; with (a) the host sees no difference.
- With (b) or (c), `ddc0_keyed_max` = 48 means DDC0 runs keyed at 48 with the host's I&Q at least
  5 ms ahead, and pauses otherwise; the run that sets the field (B4.8) is unchanged.

## Sources

- fw-m4's reading of emu's keyed PC profile (about 35 % for the sample-ready service and the FPGA
  bus reads keyed, DDC0 sending nothing), indicative, relayed by the openg7250 session
  (2026-12-21); emu to confirm the split.
- Spec B4.8, B10.7 "DDC0 beside a DUC stream" item 1, B11.7, Table B8-3, Table M-6, D35; T-B10-55,
  T-B10-58, T-B6-09, T-B4-12; decisions 0141, 0142, 0144, 0145.
