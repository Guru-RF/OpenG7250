# HIS gate review 623: spec, held branch spec/storm-guard, fe3e5fe9..05f5402d

Range: one commit on the local branch spec/storm-guard, not pushed and
held, on top of the last cleared spec head fe3e5fe9. Reviewed read-only
from a local fetch.

- 05f5402d: decision 0158, proposed.
- A3.10 gains the paragraph "Interrupt storms".
- T-A3-86 is new; T-A3-13 points to it.

Verdict: **CLEARED as a held draft, no findings.** 0158 waits on ON8ST,
with (1b) and (4a) applied in the held text and marked proposed.

## What changed

- **Item 1:** the whole-entry count becomes normative over every
  interrupt source from outside the core: the sample-ready line, the
  CH394's INT#, and any source on a vector they share. Past the cap the
  firmware MUST shed the source: it masks its line, then serves it from
  thread mode or a bounded poll. The cap stays a firmware value.
  - (1a) would set a thread floor of 250 us a ms.
  - (1b), recommended and applied: under a storm the safety tick, the
    keyed timeout, limit actions, arm drops, the session watchdog and the
    IWDG refresh keep their timing, and keyed, the backstop never acts.
    The share is information.
- **Item 4:** (4a), the same rule in every state, is applied. (4b) would
  accept the IWDG as the last resort unkeyed.
- **Item 2:** a received-size check of each open socket before INT# is
  taken again. Whether the CH394 keeps each socket's interrupt state
  until cleared is open.
- **T-A3-86:** four loads, (a) INT# toggled, (b) INT# toggled beside the
  flood, (c) INT# held, (d) DRDY toggled at 192 ksps, each in three
  states, disarmed, armed and keyed. It judges:
  - no watchdog reset;
  - the IWDG refreshed every 250 ms;
  - the P2 watchdog's arm drop;
  - the keyed-timeout window;
  - reverse power above S2 giving RF off within 10 ms;
  - the backstop never acting.

  Each case runs 100 times at a random phase.

## Checks made here

- Range: ancestor ok, 0 merges, author and committer on8st. The leak
  scan of the diff is clean; the one message hit, "CH394", is a part name
  already in HIS 40. 0 stock words.
- **Hardware facts:**
  - INT# on PC13 is HIS 40's row, VERIFIED.
  - "EXTI15_10 serves lines 10 to 15 together" is the STM32H7 vector
    table, an architecture fact. The text names it as fw-m4's design, and
    names no pin map beyond cleared HIS.
  - "An edge-triggered line gives no further edges while INT# is held"
    follows from the firmware's own EXTI configuration.
  - The CH394's per-socket interrupt retention is left open, not
    claimed. That is the right tag for a datasheet fact not yet checked.
- **No stock basis:** the cap is fw-m4's design value (040ac513), and
  the 250 us of (1a) is derived from it, not from stock.
- **Safety:** the rule tightens A3.10. Keyed, "the backstop never acts"
  makes the 20 ms backstop a fault indicator instead of the storm's
  bound. Masking is by the source's line, which fits my storm-guard
  conditions b) and e) (only line masks, no delay to an unkey). It
  leaves 0154's masked rule and 0149's budget unchanged.
- **Consistency:** the fault it answers (T-A3-13's 1.8 s in EXTI15_10) is
  stated as fw-m4 found it. T-A3-13's new pointer does not change
  T-A3-13's own judgement.

## Notes (no finding)

N1. T-A3-86 says arm drops and the keyed timeout keep their timing "as
without the storm". A radio that stops reading packets under load (c),
INT# held, drops the arm and unkeys early. That is the safe direction,
but it can pass while deaf.
- Write "no later than without the storm", as T-A3-13 says.
- Record, as information, whether the radio still answered management
  and kept reading High Priority packets under (c) (`hp_rx` rising), so
  a deaf radio is visible even though it is safe.

N2. The paragraph counts packets lost while a source is shed (`hp_rx`,
`gap_1027`, `gap_1029`). It should also say that sample-ready blocks lost
while line 10 is masked are unintended losses of B11.7: byte 30 bit [0],
`rx_lost`, `rx_late` and the sequence skip, as for DL1's shed. B11.7
covers any loss already, but the new mask is a second way to lose blocks,
and naming it keeps the count from being read as network-only.

N3. HIS routing for item 2. The open datasheet question goes to the HIS
side as an F-question on HIS 40, together with emu's two PROBABLE model
points:
- does the CH394 keep each socket's interrupt state (Sn_IR) set until
  cleared;
- is INT# level-asserted while any enabled bit is set;
- is RX space freed at RECV;
- is unicast taken only at SIPR.

All four are checked against CH394DS1. Until they are answered, emu's
model keeps its PROBABLE tags based on W5500 compatibility (HIS 40).

Cleared spec head: fe3e5fe9 stays the pushed head. The held branch
05f5402d is cleared as a draft and waits on ON8ST's word on 0158.
