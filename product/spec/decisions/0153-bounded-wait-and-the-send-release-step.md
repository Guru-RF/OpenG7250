# 0153 — The bounded wait of A3.9a item 3 for an edge right after a keyed retune's unkey

- Status: accepted (ON8ST, 2026-12-27, (a), relayed by the openg7250 session); proposed 2026-12-27. From fw-m4's question on the f3857a77 reruns of T-A3-76's keys
  check, relayed by the openg7250 session; draft by this session the same day; reworked the same
  day with emu's measurements (the step *s*, the edge's place; gate review 371 N1, N2) and fw-m4's
  placing of the refused edges and its fix (fw/v2-m1 07d02618, gate review 378), and emu's
  T-A3-76 rerun on 07d02618 (the cost of (c) measured). Recommendation: (a), revised from (c) on
  that rerun; it needs ON8ST's word (a bound and B10.5's budget by 1 ms).
- Date: 2026-12-27

## Context

A3.9a item 3 bounds the wait of a TX request edge that arrives while an RF-path change is pending,
in progress or settling by `t_rf_off` + `t_settle` **from the edge**, and names "an edge right after
an unkey, while RF is going" among the cases it covers: such an edge waits, then keys if the
request is still asserted, and **reaching the bound refuses it** (not latched, A3.1a). At the
unkey, item 4 fixes the order: RF off, RF gone (item 1), SEND released, then the T/R relay, the RX
attenuator during TX and the deferred RF-path changes, then `t_settle` (item 2) before the next key.

So the text is consistent: an edge right after an unkey waits within the bound and keys only if the
sequence ends inside it. What the sequence adds beyond `t_rf_off` + `t_settle`, counted from the
unkey, is the time from the unkey to the edge (subtracted), the firmware's lag in judging RF gone
after `t_rf_off`, and the step *s* from RF gone to the relay command. An edge that comes sooner after
the unkey than that lag plus *s* misses the bound and is refused, lawfully under item 3.

**What was measured** (T-A3-76 on the emulator keying build from fw/v2-m1 f3857a77, tb ffa50327;
emu's per-edge and per-unkey rows, cited by the run only; relayed by the openg7250 session,
2026-12-27):
- On a keyed retune (A3.9 "TX frequency": a DUC0 frequency on another RF-path state while keyed
  MUST unkey first, reason 6), the bench sends one PTT-0 datagram carrying the new frequency and
  the press (PTT 1) in the same microsecond, unnumbered, 18 to 58 ms after the last kept 1. The
  image reads the release 155 µs after arrival and unkeys on it; it reads the press 190 to 2000 µs
  later (median 270), an edge its order filter accepts. So the edge comes about 0.3 ms after the
  unkey. The earlier draft's "5 to 15 ms before the unkey" is withdrawn.
- *s*, RF gone (the unkey's PA DAC reset) to the first chain A byte after it, over all 697
  unkeys: min 12 µs, median 34 µs, max 58 µs.
- RF gone was judged at the next safety tick after `t_rf_off` (30 ms in the build): 0 to about
  2.9 ms late, the tick and not the ramp (fw-m4). Where the lag stayed under about 0.3 ms the
  settle (`t_settle` 20 ms) ended inside the 50 ms bound and the edge keyed (152 cycles); else it
  ended 0 to 2.6 ms past the bound and the edge was refused, with no key until the next edge (304
  edges). The bench's first "85 drops" was its window reading (tb fixes it); edges with PTT held
  across a retune do not occur in this run.

**The fix** (fw-m4, fw/v2-m1 07d02618, gate review 378): the safety tick is also due
at a pending unkey's RF-gone time, so RF gone is judged within one check's stretch after
`t_rf_off`: about 1 ms or less keyed or streaming, tens of µs idle. fw-m4's host test of emu's case
(keyed retune, unkey on the release, edge 0.3 ms later, 100 trials over the tick's phase): the
relays' wait ends at most 49.7 ms after the edge, inside the 50 ms bound every trial (7 of 100
refused before the fix). So with the fix today's text is met in that host test; an edge that
comes within the lag plus *s* (about 1 ms or less) after an unkey can still be refused at the
bound.

**The cost of (c), measured** (emu's T-A3-76 rerun on the emulator keying build from fw/v2-m1
07d02618, pins read store-exact on ports A, C, F and H; relayed by the openg7250 session,
2026-12-27; not counted). Each keyed retune is a release (PTT 0 with the next frequency) and the
press in the same microsecond, the previous key up. A keyed example: drive 0 at +0.245 ms after
the edge (the unkey decision), the PA DAC reset and SEND back at +30.292 ms, PA10 at +30.309, the
band's chain A writes at +30.33 and +30.35, then PA10 low and SEND up with chain A 0x82 at +50.29
to +50.31: one settle from the last relay command, keyed inside the bound. A refused one: drive 0
at +0.313, the PA DAC reset and SEND back at +30.813 (RF gone judged 0.5 ms after `t_rf_off`
from the decision), PA10 at +30.828, chain A at +30.83 and +30.87, then nothing to +75 ms with
PTT held: the settle from about +30.9 ends past the edge's 50 ms bound by a fraction of a
millisecond. RF gone is still judged 0 to about 0.8 ms after `t_rf_off` (the tick due at RF gone,
within one check's stretch). So under (c) **70 of 1001 keyed retunes (about 7 %) are refused at
the bound by a fraction of a millisecond**, plus one bench pairing artefact (key 9: release and
press entered the socket in the same microsecond, the image unkeyed correctly, drive 0 173 µs
after the release; tb names it a part; gate review 391 N1); under (a) with `t_step` 1 ms the 70
key.

B10.5 uses item 3's bound as the key latency: the underrun time MUST be at least the key latency
plus 1.25 ms and at most `KEYED_TIMEOUT` (100 ms at its floor), so HIS-07 and HIS-12 must give
`t_rf_off` + `t_settle` ≤ 98.75 ms (Table P-1 P-RF-3; A1.12 item 1; Annex P mode 1).

## Options

### (a) A fixed allowance `t_step` in the bound (recommended)

For an edge that waits on an unkey, the bound is `t_rf_off` + `t_step` + `t_settle` from the later
of the edge and the unkey; every other edge keeps `t_rf_off` + `t_settle` from the edge. `t_step`
= 1 ms covers the lag after the fix and *s*, which become firmware timing duties under A3.10,
judged by T-A3-76 on the emulator and on the radio by the radio-day row of gate reviews 358 N2 and
360 N1 (`analysis/radio-day-checklist.md` section 3), with *s* and the lag added there (gate review
371 N2). The budget becomes `t_rf_off` + `t_settle` ≤ 97.75 ms.
- For: an edge right after an unkey always keys, the 70 of 1001 of emu's rerun included; every
  part judged. Against: a normative change and 1 ms of an unmeasured budget.
- Cost: A3.9a item 3, B10.5 "Bounds", Table P-1 P-RF-3, A1.12 item 1, Annex P mode 1, T-A3-76,
  T-B10-32, the radio-day row; fw a constant; tb the bound.

### (b) A fixed allowance from the edge

The bound stays from the edge, widened by `t_step` (3 ms would have covered the lag before the
fix).
- For: one figure. Against: it widens every edge's wait, and B10.5's budget loses it all.

### (c) No change

Item 3 stands: an edge right after an unkey waits within `t_rf_off` + `t_settle` from itself and
is refused at the bound, as it says. The firmware keeps its own lag small (fw/v2-m1 07d02618: RF
gone judged within about 1 ms of `t_rf_off`, *s* tens of µs), so a keyed retune keys in practice;
a host that sees no key (`TX_STATE`) presses again.
- For: no normative change, no budget change; the text is already consistent. Against: about
  7 % of keyed retunes refused on the emulator with the fix (70 of 1001, each by a fraction of a
  millisecond), so a host's retune between overs needs a second press that often, likely more on
  the radio's slower steps; the lag and *s* are not spec duties.
- Cost: none in the spec; fw 07d02618 (gate review 378); T-A3-76 rerun on it, tb's window fixed
  to the SEND assertion.

## Recommendation

(a) with `t_step` = 1 ms, revised from (c) on emu's rerun. The text does not contradict itself
(item 3 lets the bound refuse such an edge), but with fw-m4's fix the emulator still refuses
about 7 % of keyed retunes, each by a fraction of a millisecond; 1 ms in the bound keys them all,
makes the lag and *s* judged firmware duties, and costs 1 ms of a budget not yet measured
(97.75 ms). It needs ON8ST's word. (c) remains if ON8ST prefers no budget change and accepts the
second press.

## Decision ((a); accepted)

1. **The bound for an edge that waits on an unkey.** An edge that arrives while the transmission it
   follows is still keyed, or while RF is going, waits at most `t_rf_off` + `t_step` + `t_settle`
   from the later of the edge and the unkey (RF off); every other edge keeps `t_rf_off` +
   `t_settle` from the edge (A3.9a item 3).
2. **`t_step` = 1 ms**, a firmware timing duty under A3.10: the time from `t_rf_off` to RF gone being
   judged plus the step from RF gone to the relay command is at most `t_step` at every unkey,
   judged by T-A3-76 on the emulator and by the radio-day row on the radio.
3. **B10.5's key latency** is `t_rf_off` + `t_step` + `t_settle`, so the budget is `t_rf_off` +
   `t_settle` ≤ 97.75 ms (Table P-1 P-RF-3, A1.12 item 1, Annex P mode 1); for an edge that arrives
   while still keyed the time to the unkey is not part of the key latency.

Applied (at acceptance): A3.9a item 3, B10.5 "Bounds", A1.12 item 1, Table P-1 P-RF-3, Annex P
"Measurement build" (P-RF-3 mode 1), T-A3-76, T-B10-32; `analysis/measurement-protocols.md`
(guard time and step 5's check) and `analysis/radio-day-checklist.md` section 3 follow.

## Sources

- Spec A3.9a items 1 to 4 and 3a, A3.1a, A3.9 "TX frequency", A3.10, B10.5 "Bounds", A1.12 item 1,
  Table P-1 P-RF-2 and P-RF-3, Annex P "Emulator keying build" (P-RF-3 mode 1); T-A3-09, T-A3-30,
  T-A3-76, T-B10-32; `analysis/radio-day-checklist.md` section 3; decisions 0088, 0116; fw-m4's
  question, placing and fix (fw/v2-m1 07d02618, gate review 378), and emu's measurements (fw/v2-m1
  f3857a77, emulator keying build, tb ffa50327), relayed by the openg7250 session on 2026-12-27;
  gate reviews 358 N2, 360 N1, 371 N1 and N2.
