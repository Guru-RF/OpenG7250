# Open points for transmit (M4) and safety (M3)

- Status: analysis, 2026-11-30. Input to decisions; changes nothing normative by itself. Each
  point ends with a proposal for ON8ST's decision; none is accepted yet.
- Scope: the parts of the spec that the two new firmware lines read first. fw-m3 builds M4
  transmit (the keying path, the per-band limit); fw-m4 builds M3 safety. Sections read: A1.6
  C-3 and C-6, A1.12, A3 (all), B4.8 `tx_band`, B8 Tables B8-2 and B8-3, B10 (all), Annex P,
  the A3 and B10 rows of Annex X3, design note §6 (milestones).
- Sources: the spec at `spec/draft` 6c0dec8 and the decisions it cites. Nothing from the RE
  side; hardware facts only as the spec already cites them from [HIS].

## Summary

| # | Line | Point | Proposal in one line |
|---|------|-------|----------------------|
| T1 | fw-m3 | A band whose limit in force is 0 W: how it is closed | not a transmit range in force: no key, as outside the ranges |
| T2 | fw-m3 | Power before the first measurement | cap the drive at the key from P-PWR-1, before RF |
| T3 | fw-m3 | Does the drive level act on keyer CW? | yes, one drive path for every source except the tune cycle |
| T4 | fw-m3 | The AM field of the 50 MHz `tx_band` entry once P-PWR-2 is set | 25 W, or P50 / 4 if lower |
| S1 | fw-m4 | What the arm opens, and when the TX path check pauses | the arm opens nothing; only the key sequence does |
| S2 | fw-m4 | What the start-up self-test is (fault 18) | no separate test in r1.0; start faults take the code of the check that finds them |
| S3 | fw-m4 | When sensor plausibility is judged | always once `tx` bit 4 = 1; "stuck" only where a change is expected |
| S4 | fw-m4 | Under-voltage while unkeyed | below the `UNKEY` value holds the inhibit, as over-voltage does |
| S5 | both | Who closes M3, on what evidence | an ON8ST decision on a fixed list of passed tests |
| S6 | both | Pins between reset and the boot stage (P-SYS-1) are not in the freeze rule | a gate for the first key on the radio, not a calibration entry |

Points for the HIS, not for a decision, are at the end. Points about the measured values
(P-RX-2, P-SEN, P-PWR-2), including where the built-in limits come from, are in the companion
analysis of backlog item 2.

## Transmit (fw-m3, M4)

### T1 — A band whose limit in force is 0 W

**Text.** A1.6 C-6: an owner "narrows it with the C-3 power limit per band (0 W closes a
band)". A1.6 "Lost" (0072): C-3 lost makes every band 0 W "so that TX is closed on every
band". 0079 point 1: 50 MHz is 0 W until P-PWR-2, and "TX there is closed as on any band at
0 W". A3.4c: *L* is the strictest tier for the band.

**Gap.** No rule says how a band at 0 W is closed. The key conditions of A3.1a do not name the
limit; the forward-power row of Table A3-2 acts only after a measurement (`REDUCE` within 10 ms,
then `UNKEY` 200–210 ms after `REDUCE` started). Read literally, a PTT edge on a band at 0 W
keys: the T/R relay moves, SEND is asserted (an external amplifier switches), RF starts, is
reduced, and the transmission ends 200 ms later with unkey reason 4.

*L* can be 0 only through the built-in or the persistent tier: a session write of 0 to
`LIMIT_FWD_POWER` returns to the persistent value (B8.6), and the smallest session value is
1 mW. Neither of those tiers changes while armed (C-3 drops the arm; C-6 is refused with 50).

**Proposal (a).** A `tx_band` entry whose *L* is 0 W is not a transmit range in force. A3.1a
"inside the transmit ranges in force" and Table A3-2 row "TX frequency" then cover it with no
new code: a TX request there does not key (`TX_STATE` bit 3); a retune into it while keyed
unkeys with reason 4 and limit id `LIMIT_TX_FREQ` (A3.9); `ATU_TUNE` gets `NOT_KEYABLE`
(A3.9b item 1). The record still lists the band (B4.8 is constant within a session).

**Alternative (b).** A new limit id or arm reason for "band closed". It is more visible to a
host, but it adds a code that the C-3 limit can already explain through `GET_CONFIG`.

**Change if (a).** Text in A1.6 C-6, A3.1a and the TX-frequency row of Table A3-2; one new test
(a PTT edge on a band with a C-3 limit of 0: no key, T/R and SEND unchanged; a retune into it
while keyed: unkey reason 4, `LIMIT_TX_FREQ`).

### T2 — Power before the first measurement

**Text.** Table A3-2, forward power: `REDUCE` "≤ 10 ms after the bound of Table A3-3 is exceeded
in the 100 ms window"; the detector and sensor response before that sample is hardware
(P-SEN-2). A3.4 rule 5 and A3.9b item 3 set the *tune* power "before RF starts". For PTT and CW
there is no such rule.

**Gap.** With *L* = 5 W (a C-3 limit for a licence, or for a transverter) and drive 255, the first
10 ms plus the detector response may run at full power. The limit then protects the PA, but
not the licence or a driven device.

**Proposal (a).** Once P-PWR-1 is set, at every key, before RF, the drive commanded is capped at
the drive that P-PWR-1 maps to *L* for the band in use (for class AM, to the bounds of Table
A3-3). The closed loop of Table A3-2 stays as the backstop. This is the rule A3.4 rule 5 already
makes for the tune power, widened to every key. P-PWR-1 is in the freeze rule (group P-PWR), so
no key happens before the mapping exists.

**Alternative (b).** Keep the text: an overshoot of at most 10 ms plus the detector response is
accepted and stated as a known limit in A3.4c.

**Change if (a).** A3.4 rule 4 (or a new A3.4e); P-PWR-1 must then be per band (see item 2);
one test on the reference model (with *L* = 5 W and drive 255, no window shows more than 5 W
plus the margin of P-PWR-3).

### T3 — Does the drive level act on keyer CW?

**Text.** B10.8: "High Priority byte 345 is honoured". The P2 field is the "DUC0 drive level"
(Table B7-2, byte 345). A3.4c names "the host's DUC I&Q after the drive scaling, the keyer's CW
waveform, the tune carrier" as the samples of the crest-factor estimate. P-PWR-1 maps the drive
to forward power through DAC channel 1 ([HIS] HIS 85).

**Gap.** It is not said whether the drive level also sets the power of the radio's own keyer
(CWX, B10.5a; KEY, B10.9), or only of the host's I&Q. A3.4c's wording can be read as "drive
scales the host's samples only".

**Proposal.** One drive path for every TX source: the drive level of byte 345 sets the forward
power of PTT with I&Q, of CWX and of KEY, through the mapping of P-PWR-1; `REDUCE` lowers that
same path. The ATU tune cycle alone uses the tune power (A3.9b item 3). Whether the drive acts by
DAC channel 1, by scaling the DUC samples, or both, is the firmware's choice within P-PWR-1; the
crest factor does not depend on the scale.

**Change.** B10.8 gains one sentence; A3.4c "after the drive scaling" becomes "at the drive in
force". This is a clarification; if ON8ST sees it as editorial, it needs no decision file.

### T4 — The AM field of the 50 MHz entry once P-PWR-2 is set

**Text.** B4.8 `tx_band`: [31:16] maximum power SSB/CW/FM, [15:0] maximum power AM; 50 MHz is 0
in both fields "until P-PWR-2 gives the maximum power there" (0079). P-PWR-2 lists one value,
"maximum power at 50 MHz". A3.4c: the AM carrier limit of 25 W is built in.

**Gap.** When P-PWR-2 gives one number for 50 MHz (90 W in [G7250-PUDX] and [G7250-RIGPIX]), the
text does not say what the AM field becomes.

**Proposal (a).** The AM field at 50 MHz is the AM carrier limit there: 25 W, or P50 / 4 if that
is lower, so that 100 % modulation stays within P50 PEP (for 90 W: 22.5 W). It is set together
with P-PWR-2.

**Alternative (b).** P-PWR-2 gives a separate AM value for 50 MHz, measured like the PEP value.

**Change.** The P-PWR-2 row of Table P-1 and the B4.8 `tx_band` row.

## Safety (fw-m4, M3)

### S1 — What the arm opens, and when the TX path check pauses

**Text.** A3.6b: "While TX is not armed and not keyed, the TX path MUST be blocked", checked
every 5 ms; "While armed or keyed the check is not made ... the pins concerned are those of A3.6
that the arm opens (B10.9)". B10.9 names no pin that the arm opens; its SEND row says "asserted
only while armed and keyed". A3.9a item 4 gives the key sequence (T/R relay and RX attenuator
during TX, settle, SEND, RF delay, RF) and does not place the bias (DAC channels 2, 7, 8;
P-PWR-5), the PA DAC reset (PB14) or chain A's output enable (PA10). T-A3-61 ends "armed with the
TX path open, no fault".

**Gap.** Either reading fits the text: the arm opens the path (bias on and chain A enabled for as
long as the arm lasts, which may be hours), or only the key sequence does. Under the first, the
check is off for the whole armed time and the PA idles at its bias.

**Proposal (a).** The arm opens nothing. Every pin of Table A3-6b leaves its safe level only
inside the key sequence of A3.9a item 4 (bias and chain A first, then the T/R lines and the
settle, then SEND, the RF delay and RF), and returns to it after RF is gone at the unkey. The
check of A3.6b runs whenever no transmission is keyed in the sense of A3.4d (the hang delay
counts as keyed), armed or not. The bias settle time joins the key latency, so the bound of B10.5
(`t_rf_off` + `t_settle` ≤ 98.75 ms) must hold with it; that is a question for HIS-12.

**Alternative (b).** If HIS-12 gives a bias settle time too long for the bound, the arm turns on the
bias alone (DAC channels 2, 7, 8 and PB14), and every other pin of Table A3-6b stays checked while
armed and unkeyed.

**Change.** A3.6b (the "while armed" sentence), A3.9a item 4, B10.9 (the arm row), T-A3-61
(armed and unkeyed: a forced pin gives the fault).

### S2 — What the start-up self-test is (fault code 18)

**Text.** A3.5 "Entry": "a failed start-up self-test"; Table B8-3: code 18 `SELFTEST_FAILED`,
class 2; A3.5 "Clearing": "the start-up self-check detects a persistent cause again". Code 19
`INTERNAL_ERROR` is "internal consistency error". No section lists what either test checks.

**Gap.** fw-m4 cannot build or test code 18 or 19 from the text, and a conformance test cannot
raise them.

**Proposal (a).** In r1.0 there is no separate self-test. A cause found at start takes the code
of the check that finds it: the first TX path check (16, within 100 ms of the boot stage, A3.6b),
the first sensor read (9, see S3), a processor watchdog reset or an unexpected stop (17). Code 18
stays reserved for a later self-test. Code 19 is raised for a firmware consistency check that
fails without stopping the firmware (a stop is A3.6 "Unexpected stop"); the log names the check
by a short code, as `restart: stop <code>` does. "The start-up self-check" in A3.5 then means
these first checks.

**Alternative (b).** A closed list of start-up checks under code 18 (for example the calibration
set's check value and the sensors at rest). It duplicates codes 9 and 16 and needs values
from P-SEN-2.

**Change.** A3.5 "Entry" and "Clearing", Table B8-3 codes 18 and 19; one test (a sensor model
missing at start gives code 9 at start-up, class 2, RX goes on).

### S3 — When sensor plausibility is judged

**Text.** Table A3-2, sensor plausibility: "sensor missing, stuck or out of range", action
`FAULT`. P-SEN-2's placeholder: "sensors read, but not used for limits while TX is disabled".

**Gap.** Silent on a radio with `tx` bit 4 = 1 that is unarmed: is a missing temperature
sensor a fault while nobody transmits? "Stuck" is not judgeable for forward power while no RF
is commanded, because 0 is then the right value.

**Proposal.** Once `tx` bit 4 = 1: "missing" and "out of range" are judged at every read, armed
or not, keyed or not, from the first read after start. "Stuck" is judged only where the value is
expected to change: forward and reflected power while RF is commanded; temperature and supply
over a time that P-SEN-2 gives. With `tx` bit 4 = 0 sensors are read and reported, never judged
(as now). The fault is class 2, so a sensor broken at start keeps the radio in RX only until a
reset.

**Change.** Table A3-2 row "Sensor plausibility"; the P-SEN-2 row of Table P-1 gains "time for
stuck".

### S4 — Under-voltage while unkeyed

**Text.** Table A3-2, supply voltage: "under-voltage while keyed: `REDUCE`, below a lower value
(HIS-12) `UNKEY` with inhibit; over-voltage: `UNKEY` with inhibit"; inhibits lift after 2 s
inside the range. T-B8-13 sets the over-voltage inhibit "during supply over-voltage", keyed or
not; the PA temperature inhibit holds "while above T3".

**Gap.** With the supply already below the lower value while unkeyed, a key is allowed and trips
within 10 ms: T/R, SEND and the external amplifier switch for nothing.

**Proposal.** While unkeyed, a supply below the lower (`UNKEY`) value holds the inhibit as well
(`LIMIT_INHIBIT` bit 5, lifted after 2 s inside the range). Between the lower value and the range
nothing acts until a key, because the supply sags under load and recovers when unkeyed.

**Change.** Table A3-2 row "Supply voltage"; T-B8-14 extended.

### S5 — Who closes M3, on what evidence

**Text.** Design note §6: M3 is "watchdog and safety, specified and tested": "host loss,
takeover, reset and every limit lead to the specified safe state, without TX hardware active".
B10: "Transmit MUST NOT be enabled in a firmware before M3 is closed: record `tx` bit 1 = 0". B10
also: "an r1.0 firmware MUST report `tx` bit 1 = 1".

**Gap.** Nobody is named to close M3, and there is no list of evidence. Since an r1.0 build must
report `tx` bit 1 = 1, closing M3 is a condition for r1.0.

**Proposal.** M3 closes by an ON8ST decision, on this evidence:
1. on the reference model and the emulator, every T-A3 test, the safety tests of B5 (watchdog,
   takeover, session end) and the T-B10 tests that do not need a calibrated radio pass;
2. on the radio, with RF in the safe state and dummy loads: the A3.6 pin levels within 20 µs of
   the boot stage's first instruction (scope); the unexpected-stop timing (drill F3 item 5,
   0075); the reset flags named correctly (P-SYS-2); counters kept over a `RESTART` and a
   watchdog reset (P-SYS-9, T-A3-60);
3. a list of what was not shown (for example "stuck" sensors, which need RF).

From then on a build may report `tx` bit 1 = 1. Keying on the radio still waits for `tx` bit 4
(the freeze rule) and for S6.

**Change.** Design note §6 (the M3 row) and B10's first paragraph name the decision; no spec
behaviour changes.

### S6 — Pins between reset and the boot stage are not in the freeze rule

**Text.** A3.6: "if the PA can key from floating lines, M4 waits for a mitigation (0007)". P-SYS-1
(pin states between reset and the boot stage's GPIO init) has the placeholder "outside this spec
before the boot stage runs". HIS-21 (a hardware TX drop when the MCU stops) is a residual. The
freeze rule of Annex P names groups P-RF, P-PWR, P-SEN, P-TIM and single entries, not P-SYS-1.

**Gap.** The wait that A3.6 asks for is not enforced: `tx` bit 4 can become 1 with P-SYS-1 still
open. P-SYS-1 is a board property, not a per-unit measurement, so it does not fit the calibration
set.

**Proposal.** The first key on the radio needs P-SYS-1 shown (the board holds the safe levels from
reset to the boot stage) or a mitigation decided by ON8ST. This is a gate for M4 on the radio,
recorded in the P-SYS-1 row and in the M4 row of the design note. It is not a calibration entry
and does not change `tx` bit 4.

**Change.** Annex P row P-SYS-1, design note §6 (M4 row).

## For the HIS, not for a decision

These are hardware facts that fw-m3 needs and that the spec cannot answer (AGENTS.md rule 7).
They are listed here and go to `open-questions-his.md` if ON8ST agrees.

1. The key sequence at pin level: which of the lines of Table A3-6b move, in which order, and
   whether the FPGA has a transmit enable in the 0x01 frame ([HIS] HIS 80 names one "may hold";
   P-RX-2, P-TX-1). The spec fixes only the order of A3.9a item 4 and the safe state.
2. The bias settle time after DAC channels 2, 7, 8 are written (S1; HIS-12).
3. Whether chain A's output enable (PA10) may be toggled at every key, or must stay enabled while
   any TX filter is selected (S1; HIS-07).
4. Whether P-PWR-1 depends on the band (T2; HIS-12).
