# Answer sheet for ON8ST

> **Update 2026-12-05:** ON8ST accepted every proposed decision 0084–0115 as the answer sheet
> recommends (spec/draft bc0335a; (a) throughout, except 0094 (b), 0113 (c), 0114 (b), 0115 (a)),
> and the 14 emulator tests are numbered (T-A3-E01..E09 → T-A3-69..77, T-B10-E01..E05 →
> T-B10-49..53). Where this file calls those decisions or tests "proposed", they are now accepted
> and in force; the proposed Annex P encodings are in Table P-1.

- Status: **answered** by ON8ST on 2026-12-05: every item as recommended, except items 55–57 (the
  licence, the 1.1 tag, the PR go), which stay open. Analysis, 2026-12-01, brought up to date on
  2026-12-02 (0103 point 5, 0113–0115). Changes nothing. Items 49, 52 and 53 are now decisions 0113, 0114 and 0115 (proposed). Every open choice that is ON8ST's, numbered, so
  that they can be answered in one go: per number "a", "b", "c" or a change. "Rec." is the
  recommended option. Background per decision: `analysis/decision-sheet-0084-0112.md` and the
  decision files. Acceptance is then one build and one push (`analysis/acceptance-plan-0084-0112.md`).
- Not on this sheet: questions for the HIS (`analysis/his-open-questions-order.md`) and the work of
  other sessions.

## A. Decisions 0084–0112

0113, 0114 and 0115 (proposed after the first sheet) are items 49, 52 and 53 below.

Each is proposed. "(amended)" means it was sharpened before acceptance; section B lists the
choices inside those amendments that this session made.

| # | Decision | Options | Rec. | Why |
|---|----------|---------|------|-----|
| 1 | 0084 A band at 0 W is closed | (a) outside the transmit ranges; (b) open at 0 W | a | 0 W cannot mean "transmit"; a key there is refused with `LIMIT_TX_FREQ` |
| 2 | 0085 Drive capped at the key, before RF | (a) cap from P-PWR-1 at every key; (b) the closed loop only | a | the first RF never exceeds *L* waiting for the loop |
| 3 | 0086 One drive path for every TX source; `REDUCE` on it (amended) | (a) one path; (b) the keyer at a fixed power | a | [P2] hosts set CW power with the drive |
| 4 | 0087 50 MHz AM field | (a) 25 W, or P50 / 4 if lower; (b) other | a | AM is a quarter of PEP at most, and never above 25 W |
| 5 | 0088 The arm opens nothing (amended) | (a) only the key sequence opens the TX path; (b) the arm opens the pins | a | an armed, unkeyed radio stays in the safe state |
| 6 | 0089 No separate start-up self-test | (a) start faults take their check's code, 18 reserved; (b) a self-test | a | one code per cause; nothing extra to build |
| 7 | 0090 When sensor plausibility is judged | (a) missing and out of range at every read, stuck only where a change is expected; (b) other | a | "stuck" can only be seen when the value should move |
| 8 | 0091 Under-voltage while unkeyed holds the inhibit | (a) yes; (b) no | a | no arm on a supply that would trip at once |
| 9 | 0092 Closing M3 | (a) by your decision on the evidence list; (b) other | a | a fixed list, `analysis/m3-evidence.md` |
| 10 | 0093 P-SYS-1 gates the first key on the radio | (a) yes, or a decided mitigation; (b) no gate | a | the pin states before the boot stage are not shown |
| 11 | 0094 Unit and board values (amended) | (a) everything in the calibration set; (b) unit values in the set, board values in the build | **b** | built-in limits stay never writable over the network |
| 12 | 0095 Encodings of P-SEN-1 and P-PWR-2 (amended) | (a) fixed now; (b) when measured | a | ctl, fw and tb build against them before the radio days |
| 13 | 0096 P-SEN-5 out of the freeze rule | (a) yes; (b) no | a | a receive level should not hold transmit locked |
| 14 | 0097 One power calibration for safety core and host | (a) same P-SEN-1 constants; (b) separate | a | the host and the limits read the same power |
| 15 | 0098 `GET_SENSORS_RAW` 0x0063 (amended) | (a) add it; (b) raw registers in the map | a | the P-SEN measurements need raw words without a session |
| 16 | 0099 `ANT_SELECT` 0x0501 | (a) add it; (b) not on level 1 | a | antenna selection is a basic control |
| 17 | 0100 `ATU_MODE` 0x0402 | (a) add it; (b) not on level 1 | a | ATU in or out is a basic control |
| 18 | 0101 RX attenuator and preamplifier on level 1 | (a) byte 1443 to the nearest step, `RX_PREAMP`; (b) not honoured | a | [P2] hosts set the attenuator in byte 1443 |
| 19 | 0102 P-SEN-6, temperature and current conversion | (a) add it to Annex P and the freeze rule; (b) no | a | PA temperature and current limits need a conversion |
| 20 | 0103 ATU tuned states (amended: point 5, A3.9's ATU memory recall has no case of its own in r1.0; T-A3-25 rewritten) | (a) RAM only, per `tx_band` entry and antenna; (b) stored | a | nothing to store until P-ATU-1 is known |
| 21 | 0104 Store map and compaction log line (amended) | (a) yes; (b) leave these cases to fw's own tests | a | the bench can aim store faults and judge "sector full" |
| 22 | 0105 Measurement build for keyed calibration (amended) | (a) a measurement build only, flag, caps, provisional limits; (b) provisional values in a release | a | `tx` bit 4 keeps meaning "calibrated" |
| 23 | 0106 Encodings of the other Annex P values (amended) | (a) Table P-4 now, the rest after the HIS; (b) later | a | as 12 |
| 24 | 0107 WARN hysteresis, inhibits at a reset, trips | (a) the four points as written; (b) other | a | fills four gaps that the tests found |
| 25 | 0108 The fields of a stop packet | (a) a stop changes nothing else; (b) its fields apply | a | a restart finds the receive state it left |
| 26 | 0109 Closing M4 | (a) by your decision on the evidence list, radio checks included; (b) model and emulator only | a | M4 is about RF from the radio |
| 27 | 0110 Stream reason on a slow link | (a) order 10, 8, 9: every byte reads 8; (b) keep 10, 9, 8 | a | the host learns why no stream starts |
| 28 | 0111 Own subnet while link-local | (a) every source on the link counts as inside; (b) 169.254/16 is the subnet | a | no router forwards link-local traffic, so the subnet check adds nothing |
| 29 | 0112 Bias in a measurement build | (a) P-PWR-5 from the stored set, even when incomplete; (b) a RAM-only command; (c) a built-in bias | a | no new command, and the value stays per unit |
| 30 | The 14 proposed emulator tests (Annex X3, T-A3-E01 to -E09, T-B10-E01 to -E05) | (a) accept, with numbered ids (T-A3-69 to -77, T-B10-49 to -53 after the round); (b) leave proposed | a | the image is checked against A3 and B10 before the radio |
| 31 | T-B10-01 (with `tx` bit 1 = 0, no arm) for the M3 and M4 evidence | (a) accept its skip as "not applicable": every r1.0 build reports bit 1 = 1 (0039 addendum); (b) require a run on a build with bit 1 = 0 | a | no r1.0 build can show it |

## B. This session's own choices inside the amendments

Each is in the decision text, marked as this session's proposal. Answer "keep" or give another
rule.

| # | Where | The choice | Rec. | Why |
|---|-------|------------|------|-----|
| 32 | 0086 point 4 | a `REDUCE` holds over a change of source within one transmission | keep | a switch from PTT to CWX must not escape a reduction |
| 33 | 0086 point 4 | the step of the reduction loop is the firmware's; the Table A3-2 times bound the result; the tune carrier is under the same caps and loop | keep | the spec judges outcomes, not the step |
| 34 | 0095 point 6 | outside every `tx_band` entry, each word converts with the set that gives the highest power | keep | "RF while not keyed" then reads conservatively |
| 35 | 0094 point 6 | P-RF-1, P-RF-3, P-RF-4, P-RF-5 and P-ANT-1 are board values | keep | design facts of the board, from the HIS and the radio checks |
| 36 | 0094 point 6 | P-SEN-6 is "unit or board": unit until a spec change marks it board (as P-SEN-3, P-RF-2) | keep | 0102 allows a per-unit offset; the data decide |
| 37 | 0094 point 6 | a set holds unit ids only: a board or "—" id gets 48 | keep | built-in values are never written over the network |
| 38 | 0105 items 3 and 4 | the drive cap is a byte of `SET_MEASUREMENT_FLAG` (5 bytes), at most 25 at the first setting, raised between sessions | keep | the smallest change that lets protocol 6.2 reach its upper points before P-PWR-1 |
| 39 | 0106 point 5 | P-PWR-4 always 5 bytes, the time 0 with the flag 0 | keep | one fixed length, one length check |
| 40 | 0106 point 5 | P-SEN-5's sets are receive frequency ranges (start, stop, level), not `tx_band` entries | keep | a receive level depends on the receive frequency; ctl writes this form |
| 41 | 0106 point 5 | 48 for a used count, time or capacity of 0, a flag outside its values, a P-SEN-2 pair given twice | keep | each is a value no unit can have |

## C. Bench choices of the measurement protocols (O5)

None is taken from a source; each was set so that the protocols can run. Answer "keep" or give a
value. Details: `analysis/measurement-protocols.md`.

| # | Choice | Value | Rec. |
|---|--------|-------|------|
| 42 | the margins: supply edges, temperature thresholds, measured maxima, leakage threshold | 0.3 V, 5 °C, 10 %, 6 dB | keep |
| 43 | *c2* for every filled power quantity | 50.0 (so `x / N × c1` reads as volts across 50 Ω) | keep |
| 44 | the second-harmonic level that bounds the 50 MHz maximum | −43 dBc | keep, unless your licence conditions name another |
| 45 | the fit tolerances | 5 % (forward, supply 1 % or 50 mV), 10 % (reverse) | keep |
| 46 | "writing the frame keys nothing" (1.2-a) | the forward word within 4 counts of its idle maximum | keep |
| 47 | the settled key | words from 50 ms after the PTT edge, until P-SEN-2 gives the response | keep |
| 48 | the under-voltage sweep | below the supply range, down to 11.0 V, never above the rating | keep |

## D. The radio day

| # | Question | Options | Rec. | Why |
|---|----------|---------|------|-----|
| 49 | The bench's I&Q feed while a test holds PTT on the radio (protocols 0.2). Nothing is in force: openg7250's provisional "zero for every test" is withdrawn, because zero broke T-A3-02, -14 and -24. The proposal is tb's declared feed: quiet for the SWR and fault tests, zero where a test judges "RF not commanded" **Now decision 0113 (proposed): answer it there, as for A.** | (a) zero for every test that sends none of its own; (b) a quiet non-zero feed for every such test, as the reference model's I = +64; (c) each test declares its feed: zero, quiet or its own | **c**, as tb declares it | zero leaves "RF not commanded", so the "RF while not keyed" check runs inside the key; quiet commands RF, which the SWR and fault tests need; only the test knows which it judges |
| 50 | The first flash | drill F1 (P-SYS-5) first, with its own go | give the go when the bench is ready | no flash without a proven way back |
| 51 | The first key | P-SYS-1 shown or a mitigation decided (0093), then your go | go only after 10 | the pin states before the boot stage are not known |

## E. r1.0 as built against the spec

| # | Question | Options | Rec. | Why |
|---|----------|---------|------|-----|
| 52 | S1: no streaming installer, so no return to stock over the network, though A1.8a item 3 asks for it once F1 has passed **Now decision 0114 (proposed): answer it there, as for A.** | (a) build it before r1.0; (b) name the deviation in the spec and release notes: return to stock through the controller only in r1.0 | b for r1.0, a later | the controller path is the recovery path and stays intact; the installer is large work |
| 53 | S2: `tx` bit 4 is never set at run time, and TX calibration is fixed at build time, though A1.12 item 3 asks for bit 4 from the stored set **Now decision 0115 (proposed): answer it there, as for A.** | (a) build the run-time TX path (fw PLAN 33) before r1.0; (b) name the deviation: r1.0 ships with transmit locked | **a** (0115's default): r1.0 includes the run-time TX path and is released once M4 is closed; b only by a decision that r1.0 ships before M4, against 0036 | r1.0 is M1–M5 with transmit (0036); without the path, no unit can ever transmit |

## F. Pending with P-PWR-2

| # | Question | Options | Rec. | Why |
|---|----------|---------|------|-----|
| 54 | A tune into a bad match starts at high SWR, and A3.9b item 6 ends a tune cycle on any limit unkey: with a low S2, a tune can end at its first reading | (a) set S2 high enough for tuning, from the measurements; (b) a tune-cycle exception to the S2 unkey (a decision of its own); (c) leave it, and see on the radio | a, decided with P-PWR-2 | it needs the measured S2 and the ATU's behaviour; no rule change before the data |

## G. Actions that are yours

Not choices, but nobody else can take them:
- **55** The licence (PLAN 41): `LICENSES.md` says the firmware's licence is "not yet set", and the
  repository has no GPL-3.0 text (0018 fixes GPL-3.0-or-later). Raise it with the owner (Guru-RF).
- **56** The spec tag that r1.0 implements (1.1): from `analysis/spec-1.1-changelog-draft.md`,
  after A.
- **57** The go for the PR to `main` (`analysis/r1.0-readiness.md`), last.

## H. Added after the first sheet

| # | Where | The choice | Rec. | Why |
|---|-------|------------|------|-----|
| 58 | 0103 point 5 | the ATU memory recall bullet of A3.9 is marked "no case of its own in this version", kept for finer segments; unkey reason 6 is **not** reserved, because it stays the reason of every retune that needs an RF-path change | keep | with one state per entry and antenna no recall can occur inside an entry, but retunes to another entry still unkey with reason 6 (tb's check, c855b61) |
