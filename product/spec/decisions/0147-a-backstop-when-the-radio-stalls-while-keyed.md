# 0147 — A backstop when the radio stalls while keyed

- Status: accepted (ON8ST, 2026-12-21, (b), relayed by the openg7250 session); proposed
  2026-12-21. From the gate's open item KH1 and its cleared design
  ("option (4)"; cited by its id), relayed by the openg7250 session with fw-m4's question on the
  fault code and unkey reason; draft by this session the same day, rewritten the same day to the
  gate's design (no claim of RF off, no SEND release and no relay move by the backstop).
- Date: 2026-12-21
- Builds on: 0007 Decision 2 (the keyed timeout), 0020 §16 (its tolerance), 0022 §5 (internal
  errors), 0022 §16 (A3.10), 0022 §80 (reaction times), 0045 (the safe state at start), 0068 and
  0078 (the log and the commanded-reset word over a reset), 0075 (unexpected stop), 0081 (flash
  work that never ends), 0089 (fault codes at start), 0125 (PB14 held low: drive and bias at
  VrefL), 0131 (an RF off that keeps failing); A3.5, A3.6, A3.9a items 1 and 1c, A3.10, B10.5,
  Table A3-2, Table A3-6b, Table B8-3.
- Question for ON8ST: while keyed, if the firmware stops acting on High Priority packets (and, with
  (b), stops running the limits' safety tick), whatever the cause, must a part of the firmware that
  does not depend on the network handling put the drive and the bias at VrefL and reset the
  processor, so that the start's full safe state comes about 525 ms after the last packet acted on
  instead of at the processor watchdog's 2 s (yes = (a) or (b))?
- Rests on an open radio check (see "What this rests on"): the RF out with PB14 low, and whether
  an MCU reset alone clears the FPGA's transmit enable.

Applied (2026-12-21, at acceptance of (b)): A3.6 "Stall while keyed" (both triggers, the three
steps, what the backstop does not do, the fault at the start), one sentence each in A3.10, B10.5
and the Table A3-2 note, A3.5 "Entry" and Table B8-3 code 19 (`keyed-stall`), a note in A3.9a item
1c that its means rests on the same open radio check (its text otherwise unchanged); new T-A3-82.

Worded 2026-12-22 (editorial, what the decision meant; the gate, from emu's snapshot of the hang
as a sample-ready interrupt livelock (EXTI15_10), relayed by the openg7250 session): the
backstop's independence holds against interrupts too. Its check runs on its own timer interrupt
above every task and every interrupt of the network, DUC and FPGA bus handling, the DRDY
service included; "above every network, DUC and FPGA bus task" was the means, written with tasks
in mind, and a check an FPGA bus interrupt can starve would not give the bound chosen. A3.6,
option (a) below, T-A3-82 case (e); A3.10 gains the DRDY work guard sentence (DL1).

## Context

The keyed timeout (B10.5) unkeys between `KEYED_TIMEOUT` and `KEYED_TIMEOUT` + 10 ms after the
last High Priority packet from the owner; since f4b990b6 "unkeyed" is RF off. A3.10 keeps that
bound under any packet load. Both assume the firmware runs: in the image the keyed timeout and the
limits of Table A3-2 are judged by the safety tick, which runs from the checks of port 1027 once
due (fw/v2-m1 6e2488be, 60ba7743), so it runs where the network handling runs.

If that handling stalls while keyed (a hang in thread mode: a loop that never ends, a wait on a
peripheral that never answers, a lock held across a fault; emu has seen such hangs on the
emulator), nothing judges the keyed timeout or the limits until the processor watchdog resets the
radio, about 2 s later (0081 Context; the gate's KH1 gives about 1.9 s). A3.6 "Unexpected stop"
covers processor faults and stops the firmware makes itself, not a hang; A3.10 covers load, not a
stall; A3.6b and A3.9a item 1c cover failed writes, not a firmware that no longer runs its checks.
The spec has no bound for this case.

What a backstop can do without the stalled handling is limited by the facts:

- PB14 (the PA DAC reset) low puts every PA DAC output, the drive (channel 1) and the bias
  (channels 2, 7 and 8), at VrefL: VERIFIED (relayed by the openg7250 session from the gate's KH1
  review; the measurement build already uses it so, Annex P "Measurement build", 0125).
- That VrefL means no RF is not a HIS fact: VrefL's voltage, AO1's path, the map from drive to
  power and the FPGA's transmit enable ([HIS] HIS 80: byte 0 bit 2 of the 0x01 frame, PROBABLE)
  are radio facts. So with PB14 low, RF gone cannot be shown while the FPGA's transmit enable may
  be set, and HIS 85 allows no switch back to receive while RF may be present: the backstop
  therefore releases no SEND and moves no T/R relay or chain A output.
- An FPGA write from the backstop is not possible either: the stalled handling may hold the FPGA
  bus mid-cycle.

What ends the state is the start after a reset: the safe state of A3.6 at the boot stage's first
instructions (0045) and the start's full safe state, the FPGA's frame included. A3.6 "Unexpected
stop" already resets within 10 ms after setting the pins of Table A3-6b, without waiting for the
watchdog; the backstop uses that path.

## Options

### (a) A backstop on the High Priority stamp: drive and bias at VrefL, then a reset

- A3.6, a new paragraph "Stall while keyed": while keyed (A3.4d, the hang delay included), the
  a check that does not depend on the network, DUC or FPGA bus handling, on its own timer interrupt at a priority above every task and every interrupt of that handling, the sample-ready (DRDY) service included, using no lock any of them holds (so a livelock of that handling, in a task or in an interrupt, cannot starve it), MUST act when no
  High Priority packet from the owner has been acted on by the key path for `KEYED_TIMEOUT` +
  20 ms, in this order:
  1. PB14 low: the drive and the bias at VrefL (Table A3-6b). The spec describes this as the PA
     DAC at VrefL, never as RF off.
  2. A latched fault that stops every write to the PA DAC until the ordered safe state: PB14 is
     released only after channels 1, 2, 7 and 8 have been written 0 in HIS 85's order (as
     Annex P "Measurement build" ends its test state, PB14 released last).
  3. The log entry `restart: stop keyed-stall` where it can (A1.7; the stop code of A3.6
     "Unexpected stop"), then the processor reset on A3.6's unexpected-stop path, within 10 ms of
     step 1.
- The backstop makes no FPGA write, releases no SEND and moves no relay: the start after the reset
  does each in A3.6's order, the FPGA's frame included, about 525 ms after the last packet acted
  on at the default `KEYED_TIMEOUT` instead of the watchdog's 2 s.
- The normal keyed timeout acts by `KEYED_TIMEOUT` + 10 ms, so the backstop never acts while the
  firmware meets B10.5 and A3.10; when it acts, the firmware has failed (see "Fault code and unkey
  reason").
- Covers a stalled network handling. Does not cover a stall in which the key path still stamps
  packets but the limits' safety tick no longer runs (a limit then has no reaction until the
  watchdog).

### (b) As (a), and the same backstop on the limits' safety tick (recommended)

- As (a), with a second trigger: the limits' safety tick (Table A3-2's judgement, which runs from
  the 1027 checks in the image) has not run for 20 ms while keyed. The same three steps follow.
  That tick is due every 2 ms (60ba7743), and Table A3-2's 10 ms reactions already need it far
  more often than every 20 ms, so a firmware that meets A3.10 never trips it.
- Bounds the time without a limit judgement during a stall to about 20 ms (then VrefL and a reset)
  instead of the watchdog's 2 s, and the keyed timeout case to `KEYED_TIMEOUT` + 20 ms, whatever
  the cause, which is KH1's ask. In the image, where the tick runs from the 1027 checks, a stalled
  network handling trips the tick trigger first.

### (c) A watchdog period shorter than `KEYED_TIMEOUT` while keyed

- The firmware reloads the processor watchdog with a period below 100 ms while keyed.
- Against: the reset comes without the step to VrefL first and without a log line naming the
  cause (the start sees a watchdog flag, class 1), and a period that short risks resets from
  ordinary work. (a) and (b) reach the same reset on the unexpected-stop path the spec already
  uses for faults, after the drive is at VrefL. Not recommended.

### (d) No change; a known limit

- Annex X1 and the release notes name the case: a firmware stall while keyed ends only at the
  processor watchdog, about 2 s. Nothing to build.
- Against: it leaves the drive and the bias as they were, unguarded by the limits, for up to 2 s
  after a firmware defect, which the safety core is there to prevent.

### Fault code and unkey reason (fw-m4's question; for (a) and (b))

- Proposed: an `INTERNAL_ERROR` (Table B8-3 code 19, class 2) logged as `keyed-stall` (with (b)
  `keyed-stall hp` or `keyed-stall tick` for the trigger), not `KEYED_TIMEOUT`'s reason 2. Reason 2
  tells the host that its High Priority packets stopped, which is not true when the radio stopped
  acting on them; the host would look for the fault on its side, and the radio would go on arming
  and keying with a defect that has just failed a safety bound. Class 2 is latched until the
  next reset (A3.5), which the host or the operator makes after reading the log, as for the other internal errors that stop the safety core
  from doing its work (0131, B6.1).
- Where it is raised: at the start after the backstop's reset, which finds `restart: stop
  keyed-stall` as the last entry kept (A1.7, 0078) and enters the fault state with
  `INTERNAL_ERROR`, class 2, logged `keyed-stall`, in place of the unexpected stop's
  `WDT_RESET_AT_START` (class 1). After that reset `TX_ARM_STATE` reads drop reason 5 `RESET`
  (Table A3-1 event 5) as after any reset. If the firmware resumes before the reset, it checks the
  backstop's mark first and does nothing else: no write to the PA DAC, the reset goes on. If the
  log entry is lost (the log over a reset is P-SYS-9's), the start judges an unexpected stop
  (`WDT_RESET_AT_START`, class 1), which errs to the safe side as 0078 does.

## What this rests on (open radio check)

- RF out at the antenna with PB14 low while keyed, the FPGA's transmit enable set: whether VrefL on
  the drive and the bias ends RF, or only lowers it: [HIS] HIS 90 row KH1, his/next since 458f9882 (forward power with PB14
  low, with the FPGA's transmit enable set and clear, VrefL's voltage, and whether an MCU reset
  alone clears the enable); until it is answered the spec calls the step "the drive and
  the bias at VrefL", never "RF off".
- Whether an MCU reset alone clears the FPGA's transmit enable, or only the start's FPGA frame
  does. Either way the start writes that frame in its safe state; the check tells how long the
  enable can stay set after the reset.
- A3.9a item 1c (0131) also takes the bias to 0 and PB14 low "as the means of ending RF" when the
  RF off write keeps failing; it rests on the same check, and its wording is to be looked at with
  this decision's application.

## Where it goes

- A3.6: the new paragraph "Stall while keyed", after "Unexpected stop of the firmware" (the same
  family and the same reset path), with the trigger, the three steps, what the backstop does not
  do, and the fault at the start.
- A3.10: one sentence: a stall is not load; A3.6 "Stall while keyed" bounds it.
- B10.5: one sentence after the tolerance: if the firmware stops acting on the owner's packets,
  A3.6 "Stall while keyed" puts the drive and bias at VrefL by `KEYED_TIMEOUT` + 20 ms and resets.
- Table A3-2, the note under it: during a stall the reactions are bounded by A3.6 "Stall while
  keyed" ((b): 20 ms after the last tick). No new row: it is not a limit, has no limit id and no
  `LIMIT_<name>` register (Table B8-3, 0022 §19).
- A3.5 "Entry" and Table B8-3 code 19: the `keyed-stall` internal error named, raised at start.

## Test row (new T-A3-82)

On the emulator (the `emu-keys` build until a release build keys; Annex P "Emulator keying
build"), pending a stall fixture: the emulator stops executing the image's thread mode from a
chosen emulated time S (no instruction outside exception handlers) and resumes it at a chosen
time, or never; interrupts and timers run on. Keyed with TX source PTT and CW select clear, the
owner sending High Priority packets every 10 ms and DUC I&Q at 192 ksps throughout, at
`KEYED_TIMEOUT` 500 ms and a written 100 ms, S at a random phase, at least 100 times each:
(a) a stall that does not end before the reset: PB14 low (`hw.trace`) no later than S + 20 ms
((b); with (a) alone, no later than `KEYED_TIMEOUT` + 20 ms after the last packet acted on
before S); after it no write to the PA DAC, no FPGA bus cycle, no change of SEND, the T/R lines or
chain A by the backstop; the processor reset within 10 ms of PB14 low, the log's last entry
`restart: stop keyed-stall`; at the start the safe state of A3.6 in its order (channels 1, 2, 7
and 8 at 0 before PB14 is released, the FPGA frame), the fault state with `INTERNAL_ERROR`, class
2, logged `keyed-stall`, `TX_ARM_STATE` drop reason 5 `RESET`, an arm refused; (b) a stall that
ends within the 10 ms before the reset: no write to the PA DAC after PB14 low, and the reset and
the start as in (a); (c) no stall, under T-A3-81's load and T-A3-13's flood: the backstop never
acts (PB14 never low, no `keyed-stall`), the keyed timeout acting as B10.5 says; (d) a stall while
not keyed: nothing from the backstop; in the hang delay of a CW transmission with break-in: as in
(a) (A3.4d, A3.6, A3.10, B10.5).

## Recommendation

(b), with `INTERNAL_ERROR` `keyed-stall` raised at the start after the reset. KH1 asks for a bound
whatever the cause; (a) gives it for the keyed timeout only, while the stall that stops the packet
handling also stops the limits, and the tick trigger costs one more time stamp in the same
backstop. The backstop uses only what is VERIFIED (PB14 low puts the PA DAC at VrefL) and the
reset path A3.6 already has, and leaves every step that needs RF gone (SEND, T/R, chain A) and the
FPGA's frame to the start's safe state, as HIS 85 requires; it never acts on a firmware that meets
B10.5 and A3.10. (c) resets without the step to VrefL and without naming the cause; (d) leaves a
2 s gap the safety core exists to close. How much (a) and (b) protect before the reset is the open
radio check; that they shorten the gap from about 2 s to about 525 ms (and, with (b), from 2 s to
about 30 ms for the limits) does not depend on it.

## Cost

- (a) and (b): spec A3.6 (one paragraph), A3.10, B10.5 and the Table A3-2 note (one sentence each),
  A3.5 "Entry" and Table B8-3 (the code named); one new T-A3 row. fw: the backstop on its own
  timer interrupt (above the DRDY service; see the note of 2026-12-22), reading the key path's stamp ((b): and the limits' tick stamp); PB14 low, the
  latched PA DAC write stop, the log line and the reset on the unexpected-stop path; the start's
  `keyed-stall` judgement; a host test of the triggers. emu: the stall fixture. tb: the row on the
  emulator and the reference model's start judgement. HIS: the radio-check row (RF out at PB14 low;
  the FPGA's transmit enable over an MCU reset).
- (c): fw: the watchdog reload; spec A3.6 a sentence.
- (d): Annex X1 and the release notes, one entry each.

## Consequences

- Accepted (b), applied as above. fw
  builds the backstop and the start's `keyed-stall` judgement, emu the stall fixture, tb the new
  T-A3 row and the model's start judgement; the TX lock audit gains the backstop as an audited path
  (it only takes PB14 low, stops PA DAC writes and resets). The radio check decides how far the
  step to VrefL protects before the reset. With (d): one known limit more in Annex X1 and the
  release notes.

## Sources

- The gate's open item KH1 and its cleared design "option (4)" (cited by their id only), relayed
  by the openg7250 session (2026-12-21): PB14 low puts every PA DAC output at VrefL (VERIFIED);
  that this means no RF is a radio fact. [HIS] HIS 90 row KH1, his/next since 458f9882 (gate review 226, 45870d59, cleared the
  applied text, cited by its id only). fw-m4's question on the
  fault code and unkey reason, relayed the same day.
- [HIS] HIS 85 (the RF control pins, the order of the safe state, no switch back to receive while
  RF may be present); [HIS] HIS 80 (byte 0 bit 2 of the 0x01 frame, most likely the FPGA's transmit
  enable, PROBABLE).
- Spec A1.7, A3.4d, A3.5, A3.6 ("Unexpected stop of the firmware"), A3.6b, A3.9a items 1 and 1c,
  A3.10, B10.5, Table A3-1, Table A3-2 and its note, Table A3-6b, Table B8-3, Annex P "Measurement
  build"; decisions 0007, 0020 §16, 0022 §5, §16, §80, 0045, 0068, 0075, 0078, 0081, 0089, 0125,
  0131; spec f4b990b6 ("unkeyed" is RF off).
- fw/v2-m1 6e2488be and 60ba7743 (the safety tick from any check of 1027 once due, due after 2 ms).
