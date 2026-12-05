# Spec 1.1 — draft changelog

> **Update 2026-12-05:** ON8ST accepted every proposed decision 0084–0115 as the answer sheet
> recommends (spec/draft bc0335a; (a) throughout, except 0094 (b), 0113 (c), 0114 (b), 0115 (a)),
> and the 14 emulator tests are numbered (T-A3-E01..E09 → T-A3-69..77, T-B10-E01..E05 →
> T-B10-49..53). Where this file calls those decisions or tests "proposed", they are now accepted
> and in force; the proposed Annex P encodings are in Table P-1.

- Status: analysis, 2026-12-01. A draft, input for the spec tag that r1.0 implements. Changes
  nothing normative. The version number, the date, the tag and which proposed decisions go in
  are ON8ST's; this file only gathers every change since 1.0 in one place.
- Base: version 1.0, 2026-11-21, tag `spec-v1.0` (decisions 0001–0066). Head: spec/draft
  4e6ed0f.
- Sources: `spec/CHANGELOG.md` "After 1.0" (whose editorial list this commit completes, section
  3), the decision files 0067–0112, `product-handover.md`, and `git log spec-v1.0..spec/draft --
  spec/network-interface.md`.
- Three kinds of change, kept apart:
  1. accepted decisions, in force (section 2);
  2. editorial changes and tools, which change no decision (section 3);
  3. proposed decisions and draft Annex P text, **not in force** (section 4). A 1.1 tag holds them
     only if ON8ST accepts them before it is cut; otherwise they stay after 1.1.

## 1. In one paragraph

Spec 1.1 would be 1.0 with 17 accepted decisions (0067–0083) and 24 editorial clarifications.
The decisions mostly concern the management channel and the store:
- the image check, the package file and the update path (0067, 0071, 0081);
- the log over resets and the evidence of a commanded reset (0068, 0078);
- the reply and time rules over flash work (0069, 0073);
- C-3 limits that may be lost (0072) and the 50 MHz limit (0079);
- the unexpected stop (0075) and drill F3 (0076);
- the streaming installer (0077), management details and status 32 (0074, 0080);
- DHCP behaviour (0082, 0083);
- what g7250ctl must pass (0070).

The transmit and Annex P decisions since then, 0084–0115, were accepted by ON8ST on 2026-12-05
(spec/draft bc0335a), with the 14 emulator tests: a 1.1 tag now holds them too, and section 4's
"not in force" no longer applies.

## 2. Accepted decisions (in force)

| No. | Title | Accepted | Where in the spec | Tests |
|-----|-------|----------|-------------------|-------|
| 0067 | What an image of this firmware must be: the image check, VERIFY and IDENTIFY tag 9 (with its two addenda: log words; full store, status 64) | 2026-11-22 (as at `f3c15c1`; addenda the same day) | A1.8 "Image check", "`UPDATE_VERIFY`", "Boot-stage refusals", "Log names"; A1.5; Table A1-3 (55, 64); Table M-2 tag 9 | T-A1-88, -89, -90 |
| 0068 | The log is kept over a reset without power loss (with its addendum: build readings) | 2026-11-22 | A1.7, A1.8, A3.5, P-SYS-2, P-SYS-9 | T-A1-34 rewritten, T-A1-90, -91 |
| 0069 | Reply time of requests that do flash work (with its addendum: start check) | 2026-11-22 (addendum as at `78aa233`) | A1.4, B2.3, A1.10 "The old secret in flash" | T-B5-22, T-A1-85 extended; T-A1-92 |
| 0070 | What g7250ctl must pass against the reference model | 2026-11-22 | A1.1a | — |
| 0071 | The package file | 2026-11-22 | Annex M "Package file", Table M-4 | T-A1-93 |
| 0072 | C-3 limits that may be lost | in principle 2026-11-22, in full 2026-11-23 (reading (b), points A to I, option (i)) | A1.6 C-3 and "Store writes", Table A1-4, A1.8a item 9 | T-A1-86, -87, -92, -39, T-A3-47 |
| 0073 | Time over flash work | 2026-11-22 | B2.3, A1.8, A1.10 | T-B5-22, T-A1-16, T-A1-94 |
| 0074 | Management details from the g7250ctl runs | 2026-11-22 | A1.4, A1.7, A1.8, A1.8a, A1.10; Tables M-1, M-3, M-6 | T-A1-15, -62, -80, -85, -93; T-A1-95 to -98 |
| 0075 | Unexpected stop of the firmware | 2026-11-22 | A3.6, A3.5, A1.7 | T-A3-62 |
| 0076 | Radio drill F3: torn store words, the unreadable word, and kept RAM | 2026-11-22 (as text; the drill needs its own go) | Annex P, drill F3, P-SYS-10 | T-A1-87, T-A3-62 |
| 0077 | The streaming installer: write session, power loss, identification | 2026-11-22 | A1.8a item 3, A1.10, B2.3 | T-A1-60, T-A1-15 |
| 0078 | Evidence of a commanded reset, test timings, counter details | 2026-11-22 | A1.7, A3.6, B11.1, B11.6, Table M-6, P-SYS-9 | T-A1-95, T-A3-62, T-B11-04 |
| 0079 | Built-in power limit at 50 MHz; the `SET_CONFIG` reply | 2026-11-23 (option (a)) | A1.6 C-3, A3.4c, B4.8 `tx_band`, Table M-1, Table A3-2 | T-A1-28, T-A1-96 |
| 0080 | Status 32 with no HMAC or no secret set | 2026-11-23 (with the counter `mg_auth_required`) | A1.10, A1.9, A1.4, Table M-6 | T-A1-99 |
| 0081 | Flash work that never ends | 2026-11-24 ("Beperk de 55"; reading (a), 2026-11-25) | A1.4, B2.3 | T-A1-85, -15, -16, -94 |
| 0082 | Change into DHCP mode while running | 2026-11-25 (the proposal as written) | A1.11 | T-A1-100 |
| 0083 | DHCP again after a decline | 2026-11-27 (proposal (a)) | A1.11 "Conflict on a DHCP or static address" | T-A1-73 |

The detail of each is in `spec/CHANGELOG.md` "After 1.0" and in the decision files.

## 3. Editorial changes and tools (no decision changes)

Each one, with its commit on spec/draft. This commit adds the eight marked † to
`spec/CHANGELOG.md`, where they were missing, and moves the `befde40` line into the editorial
list.

| Change | Commit |
|--------|--------|
| B2.3 "Flash work that fails", T-A1-85: RX goes on after a failed flash write, except in the update state of A1.8 | `68c0ff5` |
| T-A1-101 new: a stored static C-1 configuration is in force after a power cycle, a `RESTART` and a watchdog reset | `cab14fe` |
| B6.11: the microphone byte of `STREAM_STATUS` reads only 10, 9, 8 or 2 | `7ba936d` |
| Table P-1, P-RX-2 encoding: every field MSB first; the rate index is byte 23 of the captured frame | `8da4764` |
| T-A1-58 runs with the F1 gate simulated as open; closed, 56 | `ef736e5` |
| B4.8 `status_fill`: a bit means the field carries data, calibrated or not | `e0b6df3` |
| Table B9-1 byte 5: the ADC0 overload bit is 0 while not read | `d0ee54d` |
| B10.5a: the first element of a CW transmission keeps its full mark | `41325c5` |
| Table B8-2 `TX_STATE` bit 0: keyed for the whole continuous transmission | `b1b8b62` |
| PA temperature thresholds read "at or above" throughout | `7a62517` |
| B11.6a: the resynchronising packet is not one of the three; a waiting key counts as keyed for a release | `1d1da6b` |
| A3.1b: a DUC0 outside every range while unkeyed moves no relay | `022ce25` |
| B3.8: rounding of the phase word is the host's; checks use the word's frequency | `071057f` |
| B2.3 "High Priority bursts": firmware and host notes | `cd8acde` |
| B5.6: a discarded C&C packet does not feed the watchdog | `a4f30fc` |
| † B7: an ignored field is no RF-path change; T-A3-10, -49, -55 follow | `ef61499` |
| † A3.1b: the TX low-pass filter's MAY never overrides the TX path check | `8012cf2` |
| † T-A3-21: the A3.6 relay set at a stop, standby, link loss or takeover is its TX-side part | `174e2f9` |
| † B2.3: reads, DHCP and DUC I&Q are not flash work; T-B5-23 new, the burst cases under load | `c98f5c2` |
| † Table B8-2 `LIMIT_SWR`, `LIMIT_PA_TEMP`: read 0 until S2 (T3) is known; T-A3-03 follows | `d619a19` |
| † A3.6: lockups include a fault raised with FAULTMASK set; T-A3-62 follows | `ae417cd` |
| † B10.6 DUC0 rate and bits: `STREAM_STATUS` reasons 3 and 4; T-B10-10 follows | `1e52198` |
| † A3.9b item 1, T-B8-16: an `ATU_TUNE` in fault gets `NOT_ARMED` | `ecca1e4` |
| Test rows cite their sections (76 rows, 34 sections; `analysis/coverage-audit-m1-m5.md`) | `befde40` |

Annex P, P-SYS-9 (the persist block as a firmware-chosen range of AXI SRAM; its radio check is
T-A3-60) and lint L6 (`527c661`, `6bf5126`) came with the 0067–0071 round, and are listed in
`spec/CHANGELOG.md` beside it.

Tools:
- `tools/trace.py` lists a proposed decision as "proposed, not applied" (`75a35d4`).
- `tools/spec_lint.py` (L1, L3) and `tools/trace.py` check every four-digit decision number
  (`bb0160b`).
- Lint L6 counts a test id as defined only in a first-cell table row.

## 4. Not in force: proposed decisions and draft text

### 4.1 Draft text already in the spec, marked "proposed, not in force"

- Annex P "Proposed encodings (0095)": Tables P-2 (P-SEN-1) and P-3 (P-PWR-2) (`20aacd5`, with
  0095's later amendments).
- Annex P "Proposed encodings (0106)": Table P-4 (`7fdf929`).

If 0095 and 0106 are accepted before the tag, these move into Table P-1. If not, the tag must
either keep them marked as they are, or leave them out (ON8ST's choice).

### 4.2 Proposed decisions 0084–0112

All proposed, none accepted. Each has an apply script except 0092 and 0109, and together they
are in the dry run `applied/all`. The questions, recommendations and tests are in
`analysis/decision-sheet-0084-0112.md`.

| Area | Decisions |
|------|-----------|
| Transmit and limits | 0084 (a band at 0 W is closed), 0085 (drive capped at the key), 0086 (one drive path; `REDUCE` on it), 0088 (the arm opens nothing), 0089 (no separate start-up self-test), 0090 (sensor plausibility), 0091 (under-voltage holds the inhibit), 0107 (WARN hysteresis, inhibits at a reset, trips), 0108 (the fields of a stop packet) |
| Closing milestones | 0092 (M3), 0093 (P-SYS-1 gates the first key), 0109 (M4) |
| Annex P and calibration | 0087 (50 MHz AM field), 0094 (unit and board values; default (b)), 0095 (P-SEN-1 and P-PWR-2 encodings), 0096 (P-SEN-5 out of the freeze rule), 0097 (one power calibration), 0102 (P-SEN-6), 0105 (measurement build), 0106 (the other encodings), 0112 (bias in a measurement build) |
| New registers and commands | 0098 (`GET_SENSORS_RAW`), 0099 (`ANT_SELECT`), 0100 (`ATU_MODE`), 0101 (RX attenuator and preamplifier), 0103 (ATU tuned states in RAM) |
| Store | 0104 (store map and compaction log) |
| Network | 0110 (stream reason on a slow link), 0111 (own subnet while link-local) |

Accepting all of them at their recommended choice would add 17 test ids (555 to 572, as
`applied/all` shows) and rewrite about 20 more.

## 5. For the tag

- What the tag holds: section 2 and section 3 for certain, and section 4 only as far as ON8ST
  accepts it.
- The spec header's status line names 1.0 and "after 1.0 also 0067–0083". A 1.1 tag needs a
  status line naming 1.1 and its decisions, and a "1.1" heading in `spec/CHANGELOG.md` in place
  of "After 1.0".
- The test count is 555 at spec/draft 4e6ed0f (lint), plus the ids the accepted proposals add.
- This session does not tag or version (ON8ST's, through openg7250).
