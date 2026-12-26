# The "radio-only" skips of M1 to M5, checked against the spec

- Status: analysis, 2026-12-05. Changes nothing normative. tb's skip list for M1 to M5 (tb/v1.1
  548c0cc, as sent by tb on 2026-12-05: the emulator run of fw d449c38 for M1 and M5, the
  reference model's lists for M2 to M4) gives seven lines the reason R (radio-only) or M / R. This
  file checks each against the test's text in Annex X3 and the section it cites: does the test as
  written need the radio, or could a bench target judge it?
- Source: the spec at spec/draft 50e3481 (Annex X3 rows, B3.6, B3.8, A1.6, A1.8, B10.2, B11.6a,
  B11.9, B11.10); `analysis/m4-evidence.md` (gap 12); tb's list as sent. tb's bench code is not
  read.
- Verdicts: **holds** (the radio is needed for what is left), **wrong** (no part of the test needs
  the radio; a bench gap, B in tb's terms), **part** (one part needs the radio, the rest can be
  judged now).

## Summary

| Test | tb | Verdict | Reason in one line |
|------|----|---------|--------------------|
| T-B3-09 | R | wrong | B3.6 asks for the MAC used on the link, stable over power cycles; the emulator's link frames carry it. Uniqueness per unit (P-NET-2) is not in this test |
| T-B3-15 | M / R | holds (part) | byte 21 and `dsp_clock_hz` and the phase word in the frame are judged now; the frequency on the air needs P-RX-2 and the clock |
| T-A1-24 | R | wrong | the `MAINTENANCE` half runs on the locked image (it comes before `NOT_CALIBRATED`); the "accepted after confirmation" half needs TX unlocked, not the radio |
| T-A1-25 | R | wrong | status 57 while a session runs is judgeable now; status 50 while armed needs TX unlocked; "either level" waits for level 2 (G6), not the radio |
| T-B11-09 | R | wrong | the CH394 reports an ICMP port unreachable through registers (B11.9, B11.10); a CH394 model that raises it is a fixture |
| T-B11-13 | R | holds | the test itself puts the 8 ms and 12 ms cases on the radio; the model part is judged |
| T-B10-04 | R | wrong | a PTT bit set at the confirmation needs ordering on one link, not RF; the emulator with the TX path judges it (`analysis/m4-evidence.md` gap 12) |

Two hold and five are bench gaps. None of the seven changes a test text.

## Per test

### T-B3-09 (M1) — wrong

"Bytes 5–10 equal the unit's link MAC address and are stable across power cycles (B3.6)." B3.6:
the discovery reply carries the MAC the G7250 uses on the link. That is the source MAC of the
radio's own frames, which an emulator that models the link sees, and a cold restart of the
emulator stands in for a power cycle here, as for the other emulator tests that restart it. Whether the address is unique per unit (P-NET-2, HIS-15) is a fact of
the radio, but the test does not ask it. tb's own line says an endpoint giving `radio.mac` would
judge it. Since 0117, T-B3-35 covers the fallback on the model. Reason: B (a fixture giving the
link MAC).

### T-B3-15 (M1) — holds, as a part

Byte 21 = 1 and `dsp_clock_hz` are judged on any target, and since tb 83dbdc6 the phase word in
the 0x01 frame (HIS 80, offsets 1 and 5). "Tunes DDC0 to 7.1 MHz within the resolution of the
hardware clock" is a frequency on the air: it needs P-RX-2 (DDC0 not offered until set, B6.1), the
clock measured, and which word drives DDC0 (HIS 80, F4-Q3). M / R is right for that part only;
the rest should count as judged.

### T-A1-24 (M5) — wrong

"During an unconfirmed trial boot RX works and an arm is rejected with `MAINTENANCE`; after
confirmation it is accepted (A1)." B10.2 gives the order of reject reasons: `MAINTENANCE` comes
before `NOT_CALIBRATED`, so on the locked emulator image an arm during the trial still gets
`MAINTENANCE`, and that half can run now. "Accepted after confirmation" needs `tx` bit 4 = 1: the
unlocked model, or the emulator once r1.0's run-time TX path (0115) and a simulated set exist. No
RF. Reason: B (TX unlocked) for the second half.

### T-A1-25 (M5) — wrong

"A region change is refused with status 50 while armed or keyed on either level and with status
57 while a P2 session runs (A1)." Status 57 while a session runs is judgeable on the emulator now.
Status 50 while armed needs TX unlocked (as T-A1-24). "On either level": level 2 does not exist
before G6, so that part is out of scope, not radio. Reason: B (TX unlocked), and the level-2 part
after G6.

### T-B11-09 (M3) — wrong

"With the hardware timer disabled and the owner gone, the session stays until a takeover; an ICMP
port unreachable is logged and does not end it (B11.10)." The session staying needs no radio. The
CH394 reports a received ICMP port unreachable through registers (GINT bit UNREACH, UNIP, UNPORT;
B11.9 citing [CH394] 7.1.7); the firmware rule is to log, count `icmp_unreach` and keep the
session. An emulator whose CH394 model raises UNREACH for an injected ICMP message judges it.
What the real chip does with ICMP is T-B11-08, which records it on the radio. Reason: B (a CH394
fixture).

### T-B11-13 (M3) — holds

The test text itself: "on the reference model ... ; on the radio the 8 ms and 12 ms cases give the
stated results (B11.6a)". The model part is judged; the 8 ms and 12 ms cases are the radio's by the
test's own words.

### T-B10-04 (M4) — wrong

"A PTT bit already 1 at confirmation does not key; a later 0→1 edge does (B10)." It needs a High
Priority packet with PTT set that arrives around the arm confirmation, on the same link, and the
key decision; no RF is needed (a dummy load at most, on the radio). The reference model serves its
sockets in order, so it cannot cross them (`analysis/m4-evidence.md` gap 12, "Not modelled"); the
emulator with the TX path, or a model that can reorder its sockets, judges it. Reason: B (the TX
path on the emulator).

## What follows

- For tb: relabel T-B3-09, T-A1-24, T-A1-25, T-B11-09 and T-B10-04 from R to B, with the fixture
  or unlock each needs; count the judged halves of T-A1-24, T-A1-25 and T-B3-15 as parts.
- For the evidence: none of these moves a counted status today, so `analysis/m3-evidence.md` and
  `analysis/m4-evidence.md` stay as they are (they change only when a counted run moves a status).
- For the r1.0 checklist (`analysis/r1.0-pr-checklist.md` section 4): the radio-only list of M1
  and M5 is T-B3-15's frequency on the air and nothing else; T-B11-13's radio cases belong to M3.
