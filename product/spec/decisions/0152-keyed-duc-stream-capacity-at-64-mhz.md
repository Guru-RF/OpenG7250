# 0152 — The keyed DUC stream at 192 ksps on the 64 MHz core

- Status: accepted, (b1) applied on 2026-12-26 (ON8ST, 2026-12-25, (a) with (b) as the named fallback, and sub-choice (i);
  relayed by the openg7250 session). Proposed 2026-12-25. From fw-m4's reading of the DUC FIFO rerun
  (T-B10-55 on the emulator keying and DDC0 build, timed bus, fw/v2-m1 dedd9601), relayed by the
  openg7250 session with three questions; draft by this session the same day. fw-m4's measured
  cuts come in through the openg7250 session as they firm up; the figures below are the first
  reading. Context updated 2026-12-25 with fw-m4's answer on the bus and core split (6185106c).
  (b) conditionally decided by ON8ST on 2026-12-26 ((b1); relayed by the openg7250 session).
  **Applied (b1) on 2026-12-26**: the count at fw/v2-m1 660a2a4e measures 0.3 % margin, under
  10 % (relayed by the openg7250 session; Applied below).
- Date: 2026-12-25

Applied (2026-12-25, at acceptance): no normative requirement changes. The rule of
`ddc0_keyed_max` (0 in every build until the run on the emulator keying and DDC0 build shows 48;
B4.8, Annex P) already gives (i), and (a) keeps the requirements as they are. B10.7 gains two
informative sentences: item 1 of "DDC0 beside a DUC stream", that r1.0 ships with 0 unless the run
has passed; the firmware note of "DUC I&Q bursts", that at 64 MHz the bound is met by the
firmware's costs, the tick's work kept, not by slower status. `analysis/r1.0-pr-checklist.md`
sections 1 and 3 and the release notes (sections 2 and 5 and the list of decisions) state the
choice; T-B10-55's second half and T-B10-58 are marked open for after r1.0 there, their text
unchanged.

Applied (2026-12-26, ON8ST's word on (b), conditional): no normative change yet. Decision item 2
now holds ON8ST's choice, (b1), and its basis line; the spec text of (b1) (B9.4, `status_rates`,
Annex X1, T-B9-01; Cost) is written only once the count of the image set at fw/v2-m1 660a2a4e
measures the margin, and only if it is under 10 %. `analysis/r1.0-pr-checklist.md` section 3, the
release notes (sections 2, 4.1 and 6) and `analysis/spec-1.2-version-note-draft.md` state it.

Applied (2026-12-26, (b1)): fw-m4's reading of the timed margin rows of the 660a2a4e count, relayed
by the openg7250 session: the keyed-second margin is 0.3 % (1021980 µs of pass time in a 1025068 µs
window, the keyed second of T-B10-55's 192 half, emulator build fw-660a2a4-kd, timed), under 10 %;
fw-m4's earlier reading of about 5 % was wrong and is withdrawn. In that half (DDC0 paused,
reason 15) `gap_1029` still rises by 3 while keyed, each a datagram past 0141's 2 ms bound, as at
dedd9601; fw-m4 traces the rises most likely to one long management step (about 4.4 ms) while
keyed.
Basis line: the emulator count, fw/v2-m1 660a2a4e, emulator build fw-660a2a4-kd (timed bus),
tb 3a643810; a floor for the radio, not a radio measurement; HIS-14 and HIS-18 keep their radio
check. So (b1) applies: B9.4 (2 ms status while keyed beside a DUC stream, 1 ms kept for the
radio's own CW, the tune carrier or no DUC stream, and the tolerance with the period in force),
`status_rates` (Table B4-1: the 2 ms period stated, the record 1.2 unchanged), B10.7 "DUC I&Q
bursts" (the firmware sentence), Annex X1 D37 and T-B9-01. (b1) alone is expected to leave the
margin under 10 %: fw-m4 expects it to free about 53 ms a second, about 5.6 % margin with it.
ON8ST's decision (2026-12-26, relayed by the openg7250 session; gate review 347 F1): (b1) applied,
together with the step-bound firmware item under (a): the long steps while keyed, the `GET_STATS`
answer (4 to 6 ms) and a console print, made short so that port 1029 is served in between, the
same results at lower cost; measured by no `gap_1029` rise while keyed on the emulator's rerun.
(b2) returns to ON8ST only if (b1) and that fix together still leave `gap_1029` rising while
keyed. `analysis/r1.0-pr-checklist.md`
section 3, the release notes (sections 2 and 5) and `analysis/spec-1.2-version-note-draft.md`
state it. Then fw builds the period switch and the step fix, and tb reruns T-B9-01, T-B10-54 and T-B10-55 keyed.

- Builds on: 0006 (High Priority status every 1 ms while transmitting; option 5B, slower status
  during TX, kept as the fallback "if 1 ms is too costly"), 0053 (Table B2-2: port 1029 has 4 KB,
  the receive pool fully given out), 0141 (port 1029's burst figures and the 2 ms read bound,
  keyed and unkeyed), 0142 (DDC0 beside a DUC stream; `ddc0_keyed_max`, 0 until a run shows 48),
  0145 and 0148 (DDC0's keyed slot and its reason-17 pause), 0149 (a1) (64 MHz for r1.0, counted
  from the sample-ready service alone), A3.10, B9.4, B10.5, B10.7, Annex P "Emulator keying and
  DDC0 build", P-NET-1, [HIS] HIS 40 (the CH394's SPI clock, about 17 MHz on the board).
- Question for ON8ST: at the 64 MHz core and SPI6 at 16 MHz, the image barely keeps the owner's
  DUC stream at 192 ksps while keyed, even with DDC0 paused. Is the margin to come from firmware
  cost work alone ((a)), from slower status while keyed beside a DUC stream ((b), 0006 option
  5B), or from a faster core clock ((c), 0149 (b))?

## What the spec already decides (no decision needed)

1. **`ddc0_keyed_max` stays 0.** 0142 does not assume that DDC0 at 48 fits keyed: B4.8 and B10.7
   item 1 set the field to 48 only once a run on the gate-reviewed emulator keying and DDC0 build
   shows DDC0 at 48 keyed beside the DUC stream without loss and within the 2 ms bounds of B2.3
   and B10.7. Until then every build but that one carries 0 (Annex P), DDC0 pauses for the keyed
   interval beside a DUC stream with reason 15 (B10.7 item 1; Table B8-3), and that is conformant.
   `analysis/r1.0-pr-checklist.md` section 3 already lists the run as open. So "0 at 64 MHz" is
   the spec's default, and "48 once a cost project shows it" is the spec's path. Neither needs
   0152.
2. **Port 1029's bound holds keyed, with no margin figure.** 0141 item 1 and B10.7 "DUC I&Q
   bursts" (items 1 and 2 and the firmware note) say the radio MUST take, keyed, any sequence at
   least 1 ms apart and a back-to-back pair, each packet out of the socket within 2 ms of its
   arrival, at the SPI clock known to work (0141 item 2). With the owner's paced stream (one
   packet each 1.25 ms) a `gap_1029` rise or a DUC0 underflow while keyed fails T-B10-54 and
   B10.5 (byte 30 bit [2]). The spec states no margin; it is met or not. On fw-m4's figures it is
   not met at dedd9601 (Context).
3. **The losses fall in the safe direction.** A3.10 lets load cost the owner's packets, never
   delay an unkey or the safety tick. A dropped DUC packet keyed is an underflow (B10.5), not a
   safety fault; the tick must not be cut to make room.

What the spec does not decide is how the image gets the margin that item 2 needs at 64 MHz.
0149 (a1) kept 64 MHz from a count of the sample-ready service alone; the keyed DUC path was not
counted there.

## Context

fw-m4's reading (2026-12-25, emulator keying and DDC0 build, timed bus, fw/v2-m1 dedd9601; one
keyed second beside the owner's DUC stream at 192 ksps, DDC0 paused with reason 15, so port 1029
has the bus):

| Part | Time a second | Note |
|---|---|---|
| Pass time used (`pass_us_ps`) | 992 ms | of 1000 |
| DUC I&Q (`duc_iq`) | 716 ms | about 870 µs a datagram with its handling, 800 datagrams a second |
| Status while keyed (`status_keyed`) | 103 ms | 72 to 100 µs a status packet, one each ms (B9.4) |
| Safety tick | 92 ms | about 190 µs a call, 15 to 16 calls a pass |
| Sum of the three | about 91 % | before anything else runs |

- Any tick part or status burst beyond that costs a datagram: `gap_1029` +3 to +4, and the DUC
  FIFO underflows.
- Port 1029's socket holds 4 KiB, two 1452-byte datagrams with the chip's header, 2.5 ms at
  192 ksps (0053; 0141). The 2 ms bound from arrival includes the read.
- The read itself is near the wire time: 1452 bytes at 16 MHz take about 726 µs, so the reads
  alone are about 581 ms a second of bus time at 800 a second. A faster core does not shorten
  them; only a faster SPI clock does (P-NET-1; about 17 MHz is the board bound, [HIS] HIS 40).
  `ducproc` (about 130 µs a datagram) already overlaps the read.
- fw-m4's estimate: a 10 to 15 % cut gives the DUC a margin; `ddc0_keyed_max` 48 needs about
  16 % more on top (0142 measured DDC0 at 48 at about 17 % of the bus). fw-m4 is measuring what can
  be cut.

**Where the second goes: the bus and the core** (fw-m4, 2026-12-25, from fw/v2-m1 6185106c
`net.rs` `CsDevice`, relayed by the openg7250 session; this draft's question). During a 1029 read
the core waits on the bus. Short transactions go as a lean transfer, the core feeding and
draining SPI6 byte by byte. Long ones go by BDMA into SRAM4 while the net task copies and polls for
the end and does nothing else; only interrupts run beside it. The one overlap is `DucHeld`, keyed
beside a DUC stream: datagram n+1 comes in by BDMA while the core handles n (about 130 µs, the
`ducproc` above). From emu's keyed second (at 21.467 s, DDC0 paused):

| Part of the 992 ms busy | Time a second | Bound to |
|---|---|---|
| 1029 reads, 722 µs a datagram of wire time, 800 datagrams | about 578 ms | the bus |
| 1000 status packets sent | about 50 ms | the bus |
| The rest: the tick, the status build, the DUC handling outside the read | about 360 ms | the core |

So about 630 ms a second is bound to the bus at 16 MHz and does not shrink with the core clock.
At 128 MHz the core's part halves, freeing about 180 ms a second (about 18 %). That is fw-m4's
estimate from the load line's totals, not a measurement. A faster SPI clock would cut the bus
part, but P-NET-1 holds it at about 17 MHz ([HIS] HIS 40). fw-m4's cost work for (a) keeps the
tick's work as it is (A3.10; "What the spec already decides" item 3) and looks only for the same
results at lower cost; fw-m4's report per call follows.

## Options

### (a) Firmware cost work; the spec unchanged

- fw-m4 cuts the keyed path by the 10 to 15 % it estimates: the tick's work per call or per pass
  (not its timing, A3.10), the status packet's build and send, the DUC handling outside the
  read, and whatever overlap with the read the firmware allows. 1 ms status stays, 0141 stays,
  `ddc0_keyed_max` stays 0 unless the run passes.
- For: no deviation; no host is affected. Against: the margin is measured on the emulator, and on
  the radio the figures are a floor (0149, "On the radio these figures are a floor"); a cut that
  leaves a few per cent may be gone on the radio. Unknown size until fw-m4's numbers come.
- Cost: fw only; tb reruns T-B10-54 and T-B10-55 keyed.

### (b) Slower status while keyed beside a DUC stream (0006 option 5B)

- While keyed and the owner's DUC I&Q feeds the DUC (B2.3 "Beside a DUC stream"), High Priority
  status comes every 2 ms (b1) or every 10 ms (b2), not 1 ms; keyed with the radio's own CW or
  tune carrier, or with no DUC stream, 1 ms stays. B9.4's tolerance and T-B9-01 take the period
  in force; `status_rates` states it; Annex X1 lists the deviation, as 0006 foresaw. It mirrors
  B2.3's 10 ms for the host's High Priority packets beside a DUC stream (0142 item 4).
- Saves, on fw-m4's figures: about 50 ms a second (b1) or about 93 ms (b2), 5 or 9 % of the
  pass. (b2) is near fw-m4's 10 % on its own.
- For: a spec change of known size, no hardware fact needed. Against: a deviation from [P2]'s
  1 ms while transmitting; SWR and forward power reach the host at 2 or 10 ms (0006 5B's
  "against"); A3.4's limits act in the radio and are not slowed. A host that judges status
  timing by [P2] sees a slower period only beside its own DUC stream.
- Cost: B9.4, `status_rates`, Annex X1 one entry, T-B9-01 one case; fw a period switch; tb one
  case; backend none known (it reads what comes).
- At acceptance of (b1) or (b2) (gate review 293 N1): 0006 ties option 5B to HIS-14 and HIS-18
  showing that 1 ms is not affordable. The accepted text then names its basis, the emulator
  count of this Context (a floor for the radio, not a radio measurement), and says whether
  HIS-14 and HIS-18 still get a radio check.

### (c) A faster core clock (0149 (b))

- PLL1 from the HSI to 128 MHz, as 0149 (b) describes, for r1.0 instead of after it.
- For: halves the core-bound parts (the tick, the status build, the DUC handling outside the
  read), about 180 ms a second of the 360 (about 18 %, fw-m4's estimate, Context), which covers
  fw-m4's 10 to 15 % for the DUC margin; with 0149 it also brings 192 ksps DDC0 within the
  sample-ready budget. Against: the 630 ms a second bound to the bus does not change, and 18 %
  is short of the 10 to 15 % plus about 16 % that `ddc0_keyed_max` 48 needs, so DDC0 at 48 keyed
  would still need (a) or (b) beside it; it reverses 0149 (a1) for r1.0; it needs RM0468's and DS13311's citations first, fw's
  no-clock-code rule lifted by ON8ST, and a radio check of the supply current (0149 (b)).
- Cost: as 0149 (b): fw's `CORE_HZ` and what follows it, SPI6's prescaler to stay at 16 MHz, the
  citations; radio checks.

### Not an option: more buffer on 1029

0141 (b) and 0053: the 16 KB receive pool is fully given out; 8 KB for 1029 comes only from port
1027's two-packet hold (reversing 0054 item 1). It would widen the bound but not add capacity.

## Sub-choice for r1.0, whichever option

- (i) r1.0 ships with `ddc0_keyed_max` 0 if the run for 48 has not passed: DDC0 pauses while
  keyed beside a DUC stream (reason 15), T-B10-55's second half and T-B10-58 stay open for a
  later version, and the release notes say so.
- (ii) r1.0 waits until the run shows 48.

## Recommendation

(a) first, with (b1) as the named fallback if fw-m4's measured cut leaves less than the 10 %
fw-m4 names; (b2) only if (b1) is not enough; (c) stays with 0149 (b) for after r1.0. Sub-choice
(i). This keeps P2's status rate unless the numbers show it cannot be kept, and keeps r1.0 from
waiting on a DDC0 feature that 0142 already made conditional. ON8ST chose so on 2026-12-25.

## Decision ((a), (b) as fallback, (i); accepted)

1. **(a) Firmware cost work first; the spec unchanged.** The keyed path gets its margin from
   lower costs: the same results at lower cost, the safety tick's work kept as it is (A3.10;
   "What the spec already decides" item 3). 1 ms status while transmitting (B9.4; 0006), port
   1029's figures and its 2 ms bound (0141) stay.
2. **(b) The named fallback, decided conditionally: (b1).** If fw-m4's measured cut leaves less
   than 10 % margin on the keyed second, (b1) applies: High Priority status every 2 ms while keyed
   and the owner's DUC I&Q feeds the DUC (B2.3 "Beside a DUC stream"); keyed with the radio's own
   CW or tune carrier, or with no DUC stream, 1 ms stays (Options (b)). Basis: the emulator count
   (a floor for the radio, not a radio measurement); HIS-14 and HIS-18 keep their radio check
   (gate review 293 N1; 0006 option 5B). Applied only once the count measures the margin (ON8ST,
   2026-12-26; at acceptance on 2026-12-25 (b1) or (b2) was left to a new word from ON8ST, which
   this is; (b2) is not chosen).
3. **(i) r1.0 ships with `ddc0_keyed_max` 0** unless the run that sets 48 has passed: DDC0
   pauses while keyed beside a DUC stream (reason 15, B10.7 item 1). T-B10-55's second half and
   T-B10-58 (DDC0 at 48 keyed) stay open for a later version; r1.0 does not wait on them.
4. (c), 128 MHz, stays with 0149 (b), after r1.0.

## Cost

- (a): fw (fw-m4: the same results at lower cost, the tick's work kept); tb reruns. (b): the spec text above, fw, tb. (c): 0149 (b)'s list.
- Spec, at acceptance: (a) none beyond the checklist and release notes; (b) B9.4, `status_rates`,
  Annex X1, T-B9-01; (i) the release notes and checklist section 3.

## Consequences

- The spec stands as it is. `ddc0_keyed_max` is 0 in every build but the combined one, and r1.0
  ships with 0 unless the run passes. The keyed 1029 bound is a MUST that dedd9601 does not meet
  on fw-m4's reading; fw-m4's cost work is to meet it, the tick kept.
- If the count measures less than 10 % margin, (b1) applies (2 ms status while keyed beside a DUC
  stream), with the basis line of Decision item 2; the spec text of Cost (b) is then written. At
  10 % or more, nothing changes. The count at 660a2a4e measured 0.3 %: (b1) applied on
  2026-12-26 (Applied above).
- Whichever option, T-B10-54 and T-B10-55 keyed are rerun on the image that carries it.

## Sources

- Spec B4.8 (`ddc0_keyed_max`), B9.4 (status rates, tolerance), B10.5, B10.7 "DUC I&Q bursts" and
  "DDC0 beside a DUC stream", B2.3 "Beside a DUC stream", A3.10, Table B2-2, Annex P "Emulator
  keying and DDC0 build", Annex X1; decisions 0006 (option 5B), 0053, 0054, 0141, 0142, 0145,
  0148, 0149; P-NET-1; [HIS] HIS 40; `analysis/r1.0-pr-checklist.md` section 3; fw-m4's reading
  of the DUC FIFO rerun (fw/v2-m1 dedd9601, emulator keying and DDC0 build, timed bus), relayed by
  the openg7250 session on 2026-12-25.
