# 0153 — The bounded wait of A3.9a item 3 and the firmware's own steps at the unkey

- Status: proposed (2026-12-27). From fw-m4's question on the f3857a77 reruns of T-A3-76's keys
  check, relayed by the openg7250 session; draft by this session the same day. Needs ON8ST's word:
  it changes a bound and the hardware budget of B10.5.
- Date: 2026-12-27

## Context

A3.9a item 3 bounds the wait of a TX request edge that arrives while an RF-path change is pending
or settling by `t_rf_off` + `t_settle` **from the edge**, and names "an edge right after an unkey,
while RF is going" among the cases it covers: such an edge waits and then keys. At the unkey, item
4 fixes the order: RF off, RF gone (item 1: `t_rf_off`, or a reading below `P_rf_off`), SEND
released, then the T/R relay, the RX attenuator during TX and the deferred RF-path changes, then
`t_settle` (item 2) before the next key. T-A3-76 checks that the relays come in a later write than
SEND's release (no relay write while SEND is asserted).

So the sequence's own shortest time from the unkey to the next key is `t_rf_off` + *s* +
`t_settle`, where *s* is the firmware's step from RF gone to the relay command: SEND released,
then the relays in a later write (at least one pass of the firmware's loop). An edge that arrives
less than *s* after the unkey cannot key within `t_rf_off` + `t_settle` of itself, and item 3 then
refuses it (not latched, A3.1a): the host must press again. Item 3 says that edge is covered; the
bound as written makes it impossible. The text contradicts itself for edges within *s* of an
unkey.

fw-m4's reading (f3857a77 reruns, emulator keying build, simulated P-RF-2 and P-RF-3): over 1001
retunes, 697 key starts; 85 keys dropped by the bounded wait at 55 to 64 ms, "always just past
the bound"; the others late or never, a separate finding under rerun.

B10.5 uses the same bound as the key latency: the underrun time MUST be at least the key latency
plus 1.25 ms and at most `KEYED_TIMEOUT` (100 ms at its floor), so HIS-07 and HIS-12 must give
`t_rf_off` + `t_settle` ≤ 98.75 ms (Table P-1 P-RF-3; A1.12 item 1's write rule; Annex P mode 1,
`t_rf_off` = 98.75 ms − `t_settle`).

## Options

### (a) A fixed step allowance in the bound

The bound is `t_rf_off` + `t_settle` + `t_step` from the edge, `t_step` a fixed figure for item 4's
own steps between RF gone and the relay command, for example 5 ms (the longest tick gap fw-m4's
keyed-timeout bound assumes; gate review 358 N2). The key latency of B10.5 is that bound, so the
budget becomes `t_rf_off` + `t_settle` ≤ 98.75 ms − `t_step` (93.75 ms at 5 ms), in Table P-1
P-RF-3, A1.12 item 1's write rule and Annex P mode 1.
- For: a fixed bound a host and the bench can judge; the order of item 4 kept; the case item 3
  names keys. Against: 5 ms less of the hardware budget for P-RF-2 and P-RF-3, still unmeasured.
- Cost: A3.9a item 3, B10.5 "Bounds", Table P-1 P-RF-3, A1.12 item 1, Annex P mode 1, T-A3-76
  and T-B10-32 (the figures); fw a constant; tb the bound.

### (b) `t_settle` counted from the relay command

The bound runs `t_rf_off` from the unkey (or from the edge, the later) and `t_settle` from the
last relay command, as item 3a already counts it for the return to receive.
- For: no figure to choose; the physical times alone. Against: no fixed bound from the edge, so
  B10.5's key latency is no longer a number and the underrun time's lower bound loses its basis;
  a slow step widens the wait unseen (A3.10's "load MUST NOT delay" has no figure to hold it to).
- Cost: A3.9a item 3 and B10.5 reworded; T-A3-76's check of the bound changes form.

### (c) Leave the bound; such an edge is refused

Item 3's "an edge right after an unkey" is narrowed to edges at least *s* after it; an earlier
edge is refused and the host presses again.
- For: no budget change. Against: *s* is the firmware's own time, not a figure a host knows; a
  host that unkeys and re-keys at once (a retune between overs) loses the edge at random.

## Recommendation

(a) with `t_step` = 5 ms: it keeps a fixed, judged bound and item 4's order, makes item 3's own
case work, and costs a known 5 ms of the budget before P-RF-2 and P-RF-3 are measured. (b) leaves
B10.5 without a number; (c) puts a firmware time on the host.

## Decision

Open (ON8ST).

## Sources

- Spec A3.9a items 1 to 4 and 3a, A3.1a, B10.5 "Bounds", A1.12 item 1, Table P-1 P-RF-2 and
  P-RF-3, Annex P "Emulator keying build" (P-RF-3 mode 1), A3.10; T-A3-76, T-B10-32; decisions
  0088, 0116; fw-m4's reading of the f3857a77 reruns, relayed by the openg7250 session on
  2026-12-27.
