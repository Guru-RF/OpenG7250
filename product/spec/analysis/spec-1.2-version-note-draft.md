# Spec 1.2 — draft version note

- Status: analysis, 2026-12-26. A draft of the version note for the spec tag r1.0 ships with:
  ON8ST decided on 2026-12-26 (relayed by the openg7250 session) that the release ships with a
  spec 1.2 tag on spec/draft, cut just before the PR to `main`, with 0122–0158 in its version
  note. The tag itself waits for ON8ST's separate go; this session does not tag (openg7250 does,
  on that go). Changes nothing normative.
- Base: version 1.1, 2026-12-06, tag `spec-v1.1` (tag object 9fb579a on ebe02c9; decisions
  0001–0121). Head when drafted: spec/draft d367c6da plus this commit.
- Sources: `spec/CHANGELOG.md` "After 1.1" (its "Decisions:" and "Editorial:" lists), the decision
  files 0122–0158, `analysis/r1.0-pr-checklist.md` section 2.

## 1. In one paragraph

Spec 1.2 is 1.1 with 37 accepted decisions, 0122–0158, all accepted by ON8ST between 2026-12-06
and 2027-01-02, and the editorial changes and tools listed under "After 1.1" in
`spec/CHANGELOG.md` (97 entries under "Editorial:" when drafted). They concern mostly the
measurement and emulator test builds (0122–0125, 0127–0129, 0134, 0150), the receive and transmit
streams on one network bus at the 64 MHz core (0130, 0132, 0139–0146, 0148, 0149, 0152), the relay sequence's bounded wait (0153), masked sections and the watchdog bound (0154), CWX refused until the DUC CW ramp is designed (0155), one trip for an input that cannot be read (0156), a floor for the DUC FIFO capacity while keyed (0157), interrupt storms and the thread-mode floor (0158), the
transmit path's limits, sensors and faults (0131, 0136–0138, 0147), per-address limits (0133, 0135),
`SET_CONFIG` while armed (0126) and the licence (0151, MIT). 0152 (b) was decided conditionally and
(b1) applied on 2026-12-26, the count measuring 0.3 % margin: status every 2 ms while keyed
beside a DUC stream (section 2).

## 2. Accepted decisions (in force)

| Decision | Title | Accepted by ON8ST | Choice |
|---|---|---|---|
| 0122 | P-ATU-1: board value, or a unit value with an encoding | 2026-12-06 | (b) |
| 0123 | RF-path values of a measurement build | 2026-12-06 | (a) |
| 0124 | DUC I&Q in a measurement build | 2026-12-06 | (a) |
| 0125 | The unkeyed RF-path test of a measurement build | 2026-12-06 | (a) |
| 0126 | `SET_CONFIG` while armed, with no item that disarms | 2026-12-06 | (a) |
| 0127 | The ATU latches and the SEND contact in the unkeyed RF-path test | 2026-12-06 | (a), both questions |
| 0128 | The 50 MHz step of P-PWR-2 in a measurement build | 2026-12-06 | (a) |
| 0129 | An emulator-only test build that keys | 2026-12-09 | (a) |
| 0130 | RX loss counters in `GET_STATS` | 2026-12-09 | (a) |
| 0131 | An RF off that keeps failing at an unkey | 2026-12-09 | (a) |
| 0132 | A bound on stopping the streams | 2026-12-09 | (a) |
| 0133 | How many destinations or sources a per-address limit tracks | 2026-12-09 | (a) |
| 0134 | An emulator-only DDC0 test build | 2026-12-10 | (a) |
| 0135 | How many addresses the authentication-failure limit tracks | 2026-12-11 | (a) |
| 0136 | A P-PWR-1 whose forward power falls as drive rises | 2026-12-12 | (a) |
| 0137 | Where the sensor plausibility row gets its ranges | 2026-12-12 | (a) |
| 0138 | A PA temperature limit T3 set at or below T1 or T2 | 2026-12-13 | (a) |
| 0139 | Tolerance of the High Priority status period | 2026-12-13 | (a) |
| 0140 | Tolerance of the register-map push periods and the wideband frame period | 2026-12-14 | (a) |
| 0141 | DUC I&Q bursts the radio must take without loss | 2026-12-15 | (a) |
| 0142 | DDC0 and DUC I&Q on one network bus | 2026-12-15 | (a) |
| 0143 | When a DUC stream has ended (High Priority back to the 1 ms figure) | 2026-12-15 | (a) |
| 0144 | A DDC0 set-up that waits for the safe state | 2026-12-16 | (a) |
| 0145 | A DDC0 slot while keyed beside a DUC stream | 2026-12-19 | (c), N = 5 ms |
| 0146 | The TX enable bit in P-RX-2's byte 0 | 2026-12-20 | (a) |
| 0147 | A backstop when the radio stalls while keyed | 2026-12-21 | (b) |
| 0148 | DDC0 waiting keyed below the DUC margin: loss or pause | 2026-12-22 | (c) |
| 0149 | The core clock for r1.0 | 2026-12-22 | (a1) |
| 0150 | A simulated P-RF-3 in mode 0 for an emulator build | 2026-12-22 | (a) |
| 0151 | Licence: MIT for everything in OpenG7250 | 2026-12-24 | MIT (PLAN 41 settled) |
| 0152 | The keyed DUC stream at 192 ksps on the 64 MHz core | 2026-12-25 | (a) with (b) as the named fallback, (i); (b) conditionally decided 2026-12-26: (b1), applied that day |
| 0153 | The bounded wait of A3.9a item 3 for an edge right after a keyed retune's unkey | 2026-12-27 | (a): `t_step` 1 ms, the budget `t_rf_off` + `t_settle` ≤ 97.75 ms |
| 0154 | Masked sections, and the watchdog as the bound for a masked hang while keyed | 2026-12-28 | (a): masked sections shorter than one sample-ready period outside flash work; the IWDG's 2.177 s the last resort |
| 0155 | CWX refused until the DUC CW ramp is designed | 2027-01-02 | (b): every radio image refuses CWX until the DUC CW ramp is specified; the emulator-only keying builds keep CWX as emulator evidence |
| 0156 | One trip for an input that cannot be read (0107 item 3 amended) | 2027-01-02 | (a): one input that cannot be read is one trip in `TRIP_COUNT`, its `SENSOR_IMPLAUSIBLE` fault entry not counted again; 0107 item 3 amended |
| 0157 | A floor for the DUC FIFO capacity while keyed (P-TIM-2) | 2027-01-02 | (a): while keyed the DUC FIFO holds at least 4800 samples (25 ms), the unkeyed depth; P-TIM-2 at least 4800 |
| 0158 | Interrupt storms: every outside source counted and shed, a thread-mode floor | 2027-01-02 | (1b) and (4a): every outside interrupt source counted and shed past the cap; the safety timing kept under a storm, keyed or not; T-A3-86 |

0152 (b), conditionally decided 2026-12-26: if fw-m4's measured cut leaves under 10 % margin on the
keyed second, (b1), High Priority status every 2 ms while keyed beside a DUC stream, applies; its
basis is the emulator count (a floor for the radio, not a radio measurement), and HIS-14 and HIS-18
keep their radio check (gate review 293 N1's basis line). It is applied (B9.4, `status_rates`,
Annex X1, T-B9-01; 0152 Cost) only once the count measures the margin. Applied 2026-12-26, before
the tag: the count at fw/v2-m1 660a2a4e (emulator fw-660a2a4-kd, timed bus; tb 3a643810) measures
0.3 % (fw-m4's reading; with (b1) about 5.6 % expected), so 1.2 carries B9.4's 2 ms period
while keyed beside a DUC stream, `status_rates`' note, B10.7's firmware sentence, Annex X1 D37 and
T-B9-01.

## 3. Editorial changes and tools (no decision changes)

The "Editorial:" list under "After 1.1" in `spec/CHANGELOG.md`, newest first, as it stands at the
tag. None changes a decision; each names its source.

## 4. For the tag

- The spec header (`spec/network-interface.md`, Version and Status lines) names 1.2, its date and
  tag, and "Applies decisions 0001–0158", with 0122–0158 listed under 1.2. Its "after 1.1 also
  0122–0158" (corrected 2026-12-26 from a stale "0122–0128", to 0153 on 2026-12-27, to 0154 on 2026-12-28, to 0155 on 2027-01-02, to 0156 on 2027-01-02, to 0157 on 2027-01-02 and to 0158 on 2027-01-02) then moves under 1.2.
- `spec/CHANGELOG.md`: a heading "## 1.2 — version 1.2, <date> (tag `spec-v1.2`)" in place of
  "## After 1.1 (from 2026-12-06; not a version)", with an opening paragraph like 1.1's, and a new
  empty "After 1.2" above it.
- At the tag commit: `tools/spec_lint.py` 0 findings (609 test ids when drafted: 434 in parts A
  and B, 175 in part C), `tools/trace.py --check` and `tools/regmap.py --check` clean.
- Where r1.0 names its spec version: `analysis/release-notes-r1.0-draft.md` sections 2 and 6 and
  `analysis/r1.0-pr-checklist.md` section 2 then name 1.2 and its tag.
- The tag is cut on spec/draft just before the PR, on ON8ST's separate go (ON8ST, 2026-12-26).
