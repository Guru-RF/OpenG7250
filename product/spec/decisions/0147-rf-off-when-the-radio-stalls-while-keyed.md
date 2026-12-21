# 0147 — RF off when the radio stalls while keyed

- Status: proposed 2026-12-21, for ON8ST. From the gate's open item KH1 (cited by its id), relayed
  by the openg7250 session with fw-m4's question on the fault code and unkey reason; draft by this
  session the same day.
- Date: 2026-12-21
- Builds on: 0007 Decision 2 (the keyed timeout), 0020 §16 (its tolerance), 0022 §5 (internal
  errors), 0022 §16 (A3.10), 0022 §80 (reaction times), 0075 (unexpected stop), 0081 (flash work
  that never ends), 0089 (fault codes at start), 0131 (an RF off that keeps failing: the bias as the
  means of ending RF); A3.5, A3.6, A3.9a items 1 and 1c, A3.10, B10.5, Table A3-2, Table B8-3.
- Question for ON8ST: while keyed, if the firmware stops acting on High Priority packets or stops
  running its safety tick, whatever the cause, must RF go off within a bound of its own, set by a
  part of the firmware that does not depend on the network handling (yes = (a) or (b))?

## Context

The keyed timeout (B10.5) unkeys between `KEYED_TIMEOUT` and `KEYED_TIMEOUT` + 10 ms after the
last High Priority packet from the owner; since f4b990b6 "unkeyed" is RF off. A3.10 keeps that
bound under any packet load. Both assume the firmware runs: in the image the keyed timeout and the
limits of Table A3-2 are judged by the safety tick, which runs from the checks of port 1027 once
due (fw/v2-m1 6e2488be, 60ba7743), so it runs where the network handling runs.

If that handling stalls while keyed (a hang in thread mode: a loop that never ends, a wait on a
peripheral that never answers, a lock held across a fault; emu has seen such hangs on the
emulator), nothing judges the keyed timeout or the limits until the processor watchdog resets the
radio, about 2 s later (0081 Context; the gate's KH1 gives about 1.9 s). Meanwhile RF stays on,
at up to four times the default `KEYED_TIMEOUT` and with no SWR, current or forward-power
reaction. A3.6 "Unexpected stop" covers processor faults and stops the firmware makes itself,
not a hang; A3.10 covers load, not a stall; A3.6b and A3.9a item 1c cover failed writes, not a
firmware that no longer runs its checks. The spec has no bound for this case.

A shorter watchdog is no answer on its own: a reset while RF is present is what A1.9 and A3.6
forbid ("The reset MUST NOT start before RF is gone", HIS-13), so RF must go off before any reset
the stall leads to.

## Options

### (a) A backstop on the High Priority stamp

- A3.6, a new paragraph "Stall while keyed": while keyed (A3.4d, the hang delay included), a part
  of the firmware that runs independently of the network handling (its own timer and interrupt, at
  a priority above every network, DUC and FPGA bus task, using no lock those tasks hold) MUST take
  RF off when no High Priority packet from the owner has been acted on by the key path for
  `KEYED_TIMEOUT` + 20 ms: RF off no later than `KEYED_TIMEOUT` + 20 ms after the last packet
  acted on. RF off is by the means of A3.9a item 1c (the PA bias, DAC channels 2, 7 and 8, and
  PB14 to their safe levels of Table A3-6b), not by an FPGA write, since the stalled handling may
  hold the bus. RF gone then counts as in item 1c; the same part releases SEND once RF is gone
  (between `t_rf_off` and `t_rf_off` + 10 ms where the guard time is used), and no relay moves
  while RF is present. The T/R relay and chain A return when the firmware runs again, or by the
  reset's safe state of A3.6, after RF is gone.
- The normal keyed timeout acts by `KEYED_TIMEOUT` + 10 ms, so the backstop never acts while the
  firmware meets B10.5 and A3.10; when it acts, the firmware has failed, which is a fault (see
  "Fault code and unkey reason" below).
- Covers a stalled network handling. Does not cover a stall in which the key path still stamps
  packets but the safety tick no longer runs (a limit then has no reaction until the watchdog).

### (b) As (a), and a backstop on the safety tick as well (recommended)

- As (a), and the same independent part also takes RF off, the same way, when the safety tick has
  not run for 20 ms while keyed: RF off no later than 20 ms after the last safety tick. The tick is
  due every 2 ms in the image (60ba7743), and Table A3-2's 10 ms reactions already need it far more
  often than every 20 ms, so a firmware that meets A3.10 never trips it.
- Bounds every Table A3-2 reaction during a stall to about 20 ms instead of the watchdog's 2 s, and
  the keyed timeout to `KEYED_TIMEOUT` + 20 ms whatever the cause, which is KH1's ask. In the image,
  where the tick runs from the 1027 checks, a stalled network handling trips the tick backstop
  first.

### (c) A watchdog period shorter than `KEYED_TIMEOUT` while keyed

- The firmware reloads the processor watchdog with a period below 100 ms while keyed.
- Against: the reset would come while RF is present, which A1.9 and A3.6 forbid (HIS-13: the PA,
  SEND and relay lines during a reset are not known); and a period that short risks resets from
  ordinary work. Listed for completeness, not recommended.

### (d) No change; a known limit

- Annex X1 and the release notes name the case: a firmware stall while keyed ends only at the
  processor watchdog, about 2 s. Nothing to build.
- Against: it leaves RF on, unguarded by the limits, for up to 2 s after a firmware defect, which
  the safety core is there to prevent.

### Fault code and unkey reason (fw-m4's question; for (a) and (b))

- Proposed: an `INTERNAL_ERROR` (Table B8-3 code 19, class 2) logged as `keyed-stall` (A1.7, the
  short fixed code of 0075's form; with (b) `keyed-stall hp` or `keyed-stall tick` for the
  trigger), not `KEYED_TIMEOUT`'s reason 2. The keyed unkey then reads as for every fault entry
  (A3.5 "Entry"): `TX_STATE` unkey reason 5 (arm dropped), `TX_ARM_STATE` drop reason 6 `FAULT`.
- Why not reason 2: reason 2 tells the host that its High Priority packets stopped, which is not
  true when the radio stopped acting on them; the host would look for the fault on its side, and
  the radio would go on arming and keying with a defect that has just failed a safety bound.
  Class 2 holds the arm until a reset, as for the other internal errors that stop the safety core
  from doing its work (0131, B6.1).
- Order: the independent part takes RF off first and releases SEND once RF is gone; it sets a
  mark that the firmware checks first when it runs again, then enters the fault state, makes the
  RF off write it still owes (as A3.9a item 1c), logs `keyed-stall` and pushes the states. If the
  firmware never runs again, the processor watchdog resets it and the start reports
  `WDT_RESET_AT_START` (code 17, class 1, A3.5; 0089), as for any hang today; RF was already off.
  Whether the mark should survive that reset to raise class 2 at start is left to P-SYS-9 (kept
  RAM) and not part of this proposal.

## Where it goes

- A3.6: the new paragraph "Stall while keyed", after "Unexpected stop of the firmware" (the same
  family: the firmware not doing its work), with the rule, the means, the order and the fault.
- A3.10: one sentence: a stall is not load; A3.6 "Stall while keyed" bounds it.
- B10.5: one sentence after the tolerance: if the firmware stops acting on the owner's packets,
  A3.6 "Stall while keyed" takes RF off by `KEYED_TIMEOUT` + 20 ms.
- Table A3-2, the note under it: during a stall the reactions are bounded by A3.6 "Stall while
  keyed" ((b): 20 ms after the last tick). No new row: it is not a limit, has no limit id and no
  `LIMIT_<name>` register (Table B8-3, 0022 §19).
- A3.5 "Entry" and Table B8-3 code 19: the `keyed-stall` internal error named.

## Test row (new T-A3-82)

On the emulator (the `emu-keys` build until a release build keys; Annex P "Emulator keying
build"), pending a stall fixture: the emulator stops executing the image's thread mode from a
chosen emulated time S (no instruction outside exception handlers) and resumes it at a chosen
time, or never; interrupts and timers run on. Keyed with TX source PTT and CW select clear, the
owner sending High Priority packets every 10 ms and DUC I&Q at 192 ksps throughout, at
`KEYED_TIMEOUT` 500 ms and a written 100 ms, S at a random phase, at least 100 times each:
(a) a stall of 1000 ms: the bias channels 2, 7 and 8 at 0 and PB14 low (`hw.trace`) no later than
S + 20 ms ((b); with (a) alone, no later than `KEYED_TIMEOUT` + 20 ms after the last packet acted
on before S), with no FPGA bus cycle started by the backstop; SEND released between `t_rf_off`
and `t_rf_off` + 10 ms after it; no relay moves while RF is present; after the stall, the fault
state with `INTERNAL_ERROR`, class 2, logged `keyed-stall`, `TX_STATE` unkey reason 5,
`TX_ARM_STATE` drop reason 6, the RF off write made, an arm refused; (b) a stall that never ends:
RF off and SEND as in (a), then the processor watchdog reset, and at the start `WDT_RESET_AT_START`
(class 1) and the safe state of A3.6; (c) no stall, under T-A3-81's load and T-A3-13's flood: the
backstop never acts (no `keyed-stall`), the keyed timeout acting as B10.5 says; (d) a stall while
not keyed, and in the hang delay of a CW transmission with break-in: unkeyed, nothing from the
backstop; in the hang delay, SEND released and the fault entered as in (a) (A3.4d, A3.6, A3.10,
B10.5).

## Recommendation

(b), with `INTERNAL_ERROR` `keyed-stall`. KH1 asks for a bound on RF off whatever the cause; (a)
gives it for the keyed timeout only, while the stall that stops the packet handling also stops the
limits, and the tick backstop costs one more time stamp in the same independent part. The bound
uses the means 0131 already makes the firmware hold (bias and PB14, not the bus), so it adds no new
way of ending RF, and it never acts on a firmware that meets B10.5 and A3.10. (c) breaks the
rule that no reset starts under RF; (d) leaves a 2 s gap the safety core exists to close.

## Cost

- (a) and (b): spec A3.6 (one paragraph), A3.10, B10.5 and the Table A3-2 note (one sentence each),
  A3.5 "Entry" and Table B8-3 (the code named); one new T-A3 row. fw: an independent part on its
  own timer and interrupt, reading the key path's stamp ((b): and the tick's), with the means of
  0131 and SEND's pin; the mark and the fault entry when thread mode runs again; a host test of the
  two triggers. emu: the stall fixture. tb: the row on the emulator and the reference model's
  fault entry.
- (c): spec A3.6 and A1.9 would have to allow a reset under RF; fw: the watchdog reload.
- (d): Annex X1 and the release notes, one entry each.

## Consequences

- Proposed, not applied; nothing in the spec changes until ON8ST decides. With (a) or (b): fw
  builds the independent backstop and the `keyed-stall` fault entry, emu the stall fixture, tb
  the new T-A3 row and the model's fault entry; the TX lock audit gains the backstop as an
  audited path (it only ends RF and releases SEND). With (d): one known limit more in Annex X1 and
  the release notes.

## Sources

- The gate's open item KH1 (cited by its id only), relayed by the openg7250 session
  (2026-12-21), with fw-m4's question on the fault code and unkey reason.
- Spec A1.9, A3.4d, A3.5, A3.6 ("Unexpected stop of the firmware"), A3.6b, A3.9a items 1 and 1c,
  A3.10, B10.5, Table A3-2 and its note, Table A3-6b, Table B8-3; decisions 0007, 0020 §16, 0022
  §5, §16, §80, 0075, 0081, 0089, 0131; spec f4b990b6 ("unkeyed" is RF off).
- fw/v2-m1 6e2488be and 60ba7743 (the safety tick from any check of 1027 once due, due after 2 ms).
