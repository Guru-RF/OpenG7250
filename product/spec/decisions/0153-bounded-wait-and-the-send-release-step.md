# 0153 — The bounded wait of A3.9a item 3 for an edge that comes before the unkey it waits for

- Status: proposed (2026-12-27). From fw-m4's question on the f3857a77 reruns of T-A3-76's keys
  check, relayed by the openg7250 session; draft by this session the same day; reworked the same
  day with emu's measurement of the step *s* (gate review 371 N1, N2) and fw-m4's reading of where
  the dropped edges come from. Needs ON8ST's word: every option changes item 3's bound, and (a)
  also B10.5's budget by 1 ms.
- Date: 2026-12-27

## Context

A3.9a item 3 bounds the wait of a TX request edge that arrives while an RF-path change is pending,
in progress or settling by `t_rf_off` + `t_settle` **from the edge**. It names "an edge right after
an unkey, while RF is going" among the cases it covers. At the unkey, item 4 fixes the order: RF
off, RF gone (item 1: `t_rf_off`, or a reading below `P_rf_off`), SEND released, then the T/R
relay, the RX attenuator during TX and the deferred RF-path changes, then `t_settle` (item 2)
before the next key.

**Where the dropped edges come from** (fw-m4's reading from the code, 2026-12-27, matching emu's
111 cycles at 55 to 64.7 ms; relayed by the openg7250 session). On a keyed retune to another band
(A3.4 "TX frequency": a DUC0 frequency that needs another RF-path state while keyed MUST unkey
first, unkey reason 6; keying again needs a new 0→1 request), the host's PTT edge for the new band
**arrives before the image's unkey** of the running transmission: the unkey comes 5 to 15 ms after
the edge (the image's own latency in reading port 1027 and acting on the retune; beside a DUC
stream port 1027 may be read up to 10 ms after arrival, B2.3). RF gone is that unkey + `t_rf_off`
(30 ms in the build), and the settle ends `t_settle` (20 ms) later: 55 to 65 ms after the edge,
past the 50 ms bound from the edge, so item 3 refuses the edge (not latched, A3.1a) and the host
must press again. Item 3 does not name this case (an edge that arrives while still keyed, before
the unkey it then waits for); its bound from the edge leaves no room for the unkey's own latency.

**The step *s*** (emu, 2026-12-27; T-A3-76 on the emulator keying build from fw/v2-m1 f3857a77,
tb ffa50327; emu's per-unkey rows, cited by the run only): from RF gone (the unkey's PA DAC
reset) to the first chain A byte after it, over all 697 unkeys, min 12 µs, median 34 µs, max
58 µs (from PF6 at 0: 9, 27 and 48 µs); the 111 unkeys 55 to 64.7 ms after their key start show
19, 33 and 50 µs, no different. So *s* (item 4's SEND release before the relay command) is tens of
microseconds and does not cause the drops. It still makes item 3's bound unreachable by *s* for an
edge right after an unkey; a sliver, but the same kind of gap. The earlier draft's 5 ms was gate
review 358 N2's assumed tick gap, not a measured *s* (gate review 371 N1).

Other figures from the same run, outside this decision: 697 key cycles for 1001 PTT rising edges
delivered (304 coalesced or arriving during the previous retune); 594 High Priority datagrams with
PTT dropped at the full socket (repeats); PTT edge to the key frame min 19.5, median 49.3, max
149.3 ms; relay command to the next key's edge min 1.4, median 53.5, max 116.7 ms. tb's first
"85 drops" was its window reading; tb fixes its window to the SEND assertion.

B10.5 uses item 3's bound as the key latency: the underrun time MUST be at least the key latency
plus 1.25 ms and at most `KEYED_TIMEOUT` (100 ms at its floor), so HIS-07 and HIS-12 must give
`t_rf_off` + `t_settle` ≤ 98.75 ms (Table P-1 P-RF-3; A1.12 item 1's write rule; Annex P mode 1,
`t_rf_off` = 98.75 ms − `t_settle`). The spec states no figure of its own for the unkey's latency
on a retune or a PTT release beyond port 1027's read bound (2 ms, or 10 ms beside a DUC stream,
B2.3).

## Options

### (a) Count item 3's bound from the later of the edge and the unkey (recommended)

For an edge that waits on an unkey (arriving before it or while RF is going), the wait is bounded
by `t_rf_off` + `t_step` + `t_settle` counted from the later of the edge and the unkey (RF off);
for every other edge the bound stays `t_rf_off` + `t_settle` from the edge. The time from the
edge to the unkey is the unkey's own latency, bounded by its own rules: port 1027's read bound (B2.3)
and the unkey's step to RF off, for which the spec then states a figure (for example 5 ms after the
packet is read, judged on the emulator). `t_step` = 1 ms covers *s* (at most 58 µs measured) with
margin for the radio's slower steps; *s* ≤ `t_step` becomes a firmware timing duty under A3.10,
judged by T-A3-76 on the emulator (RF gone to the relay command, every unkey, the latest judged)
and on the radio by the radio-day row of gate reviews 358 N2 and 360 N1
(`analysis/radio-day-checklist.md` section 3), with *s* added there (gate review 371 N2).
- B10.5's key latency for an edge from unkeyed becomes `t_rf_off` + `t_settle` + `t_step`, so the
  budget is `t_rf_off` + `t_settle` ≤ 97.75 ms. An edge that arrives while still keyed waits in
  addition for the unkey's latency; that host is already streaming its I&Q, and the DUC FIFO is
  emptied at the unkey (B10.7), so its underrun starts at the key as for any edge. Whether B10.5's
  lower bound on the underrun time must also cover that latency is part of this choice; the
  recommendation is no, for that reason.
- For: the keyed retune keys without a second press; a bound a host and the bench can judge;
  item 4's order kept; 1 ms of a budget not yet measured. Against: a bound in two parts; a new
  figure for the unkey's step.
- Cost: A3.9a item 3 (the case named, the bound's start), B10.5 "Bounds", Table P-1 P-RF-3, A1.12
  item 1, Annex P mode 1, the unkey's step figure (A3.4 "TX frequency" and B10.5's PTT release);
  T-A3-76 (*s* and the edge before the unkey), T-B10-32, T-A3-30 or a new row for the edge before
  the unkey; the radio-day row; fw: the bound's start and a constant; tb: the bound.

### (b) A fixed allowance from the edge

The bound stays from the edge, widened by `t_step` large enough for the unkey's latency and *s*
(here at least 15 ms, the measured edge-to-unkey time).
- For: one figure. Against: the edge-to-unkey time is not a fixed figure (it depends on the read
  bound and the load), so any `t_step` is a guess; B10.5's budget loses the whole of it
  (83.75 ms at 15 ms).

### (c) Refuse such an edge

Item 3 says that an edge arriving while still keyed, before the unkey it would wait on, is refused
(not latched); the host presses again once the unkey is seen (`TX_STATE`). *s* is still bounded
as in (a) for the edge right after an unkey, or the case narrowed by *s*.
- For: no budget change; the image's behaviour today. Against: a keyed retune always needs a
  second press; a host that sends the new band's frequency and PTT together loses the edge.

## Recommendation

(a): count the wait from the later of the edge and the unkey, with `t_step` = 1 ms for *s* and a
stated figure for the unkey's own step. It makes the keyed retune key, keeps every part of the wait
bounded and judged, and costs 1 ms of the budget (97.75 ms). It needs ON8ST: it changes item 3's
bound and B10.5's budget. (c) is the choice if ON8ST wants no budget change and accepts the second
press.

## Decision

Open (ON8ST).

## Sources

- Spec A3.9a items 1 to 4 and 3a, A3.1a, A3.4 "TX frequency", A3.10, B2.3 "Beside a DUC stream",
  B10.5 "Bounds", B10.7, A1.12 item 1, Table P-1 P-RF-2 and P-RF-3, Annex P "Emulator keying build"
  (P-RF-3 mode 1); T-A3-30, T-A3-76, T-B10-32; `analysis/radio-day-checklist.md` section 3;
  decisions 0088, 0116; fw-m4's question and reading of the code, and emu's measurement of *s*
  (fw/v2-m1 f3857a77, emulator keying build, tb ffa50327), relayed by the openg7250 session on
  2026-12-27; gate reviews 358 N2, 360 N1, 371 N1 and N2.
