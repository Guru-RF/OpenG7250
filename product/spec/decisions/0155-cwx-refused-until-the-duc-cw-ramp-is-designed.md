# 0155 — CWX refused until the DUC CW ramp is designed

- Status: accepted (ON8ST, 2027-01-02, (b), relayed by the openg7250 session). Proposed 2026-12-29, from the gate's view on the go (relayed by the openg7250 session):
  CW is out of any keying go until the DUC CW ramp is designed and reviewed, spec first, then
  firmware, and is on the release path. Draft by this session; gate review 539 chose (b) and set
  the text's conditions (one admission check, the emulator builds' one feature line, a refusal row
  on the model, the line on host CW as DUC I&Q); reworked to (b) the same day. Recommendation: (b);
  it needs ON8ST's word, put to ON8ST by the openg7250 session.
- Date: 2026-12-29
- Builds on: B10.5a (CWX, keyer timing), B10.5b (break-in), Table B10-1 byte 17 (the CW ramp
  period), A3.1a (key conditions, not latched), A3.9a item 4 (the key sequence), 0030 (KEY not
  used in v1.0), 0011 (level 2 only after G6), 0129, 0142 and 0150 (the emulator-only keying
  builds).
- Question for ON8ST: should every image built for a radio refuse every CWX key, fail-closed,
  until a version of the spec specifies the DUC CW ramp, the emulator-only keying builds keeping
  CWX for their emulator evidence?


Applied (2027-01-02, at acceptance): B10.5b item 4 and the pointers of the held draft (B10.5, the "Host CWX" row of B10.9, the emulator keying builds' feature line), T-B10-59; `spec/CHANGELOG.md` "Decisions:"; the decision lists (`product-handover.md`, `design-note.md`, the 1.2 version note, `analysis/r1.0-pr-checklist.md` section 1, the release notes section 2); the header's Status line.
## Context

With CWX the radio's keyer forms the RF: the DUC gets the keyer's CW waveform, zero between the
elements, with the ramp period of DUC-specific byte 17 (5 to 10 ms honoured, 8 ms default;
B10.5b item 3; Table B10-1). The spec names the period and where it is measured (the 50 % points
of the RF envelope, B10.5a "Keyer timing" item 6), but not the ramp itself: its shape, how it is
formed in the DUC samples, its level against the drive and the PEP estimate of A3.4c, where it
sits against the key sequence and the RF delay, and how an element's ramp ends at an unkey
before its end. Whether the hardware CW path can shape the ramp is open in HIS-12 (Table B10-1
byte 17). An element sent without a designed ramp is a hard keyed carrier, with key clicks
outside the channel. The gate holds that CW cannot be in a keying go until that ramp is designed
and reviewed.

In v1.0 CWX is the only CW source of the radio's own keyer that can key: KEY is not used (0030)
and level 2, with TCI `KEYER` and CW text, is not offered before G6 (0011; part C). CW sent by the
host as DUC I&Q under PTT (B10.5) is a PTT transmission with the host's own waveform; it does not
use the radio's ramp.

## Options

- (a) Every build refuses a CWX key, fail-closed (no SEND, no relay, no bias or drive, not
  latched), until a spec version specifies the ramp; the CWX rows wait for that version.
- (b) As (a) for every image built for a radio; the emulator-only keying builds (0129, 0142,
  0150) MAY keep CWX keying, so that the CWX rows (T-B10-34 to T-B10-46, T-B10-51 and the others
  that use CWX) stay exercised; their runs are emulator evidence only and never count for a radio
  go.
- (c) No rule; CW keys with an undesigned ramp (the gate's view rules this out).

(a) leaves the CWX rows (T-A3-11's break-in part, T-B10-51 and the others) with no build to run on
until the ramp; (b) keeps them as emulator evidence, at the cost of one feature line in the
emulator builds, which never key a radio (0129).

## Decision ((b); accepted)

B10.5b item 4: until a version of the spec specifies the DUC CW ramp, every image built for a
radio MUST refuse every CWX request, with break-in set or clear: it is no key of A3.1a and forms no
element; it commands no RF-path relay, asserts no SEND, applies no bias and sets no drive; it is not
latched; `TX_STATE` never shows TX source 2. Inside the owner's PTT transmission with break-in clear
a CWX element forms no RF and the PTT transmission goes on as B10.5b item 2 says. The refusal is one
admission check that every CWX request meets before any output moves. The emulator-only keying
builds (0129, 0142, 0150) MAY pass CWX at that check; that one feature line, behind their emulator
identity check, is their only difference from the rule, and their CWX runs stay emulator evidence
(T-A3-11, T-B10-51 and the other CWX rows). Host CW as DUC I&Q under PTT is a PTT transmission: not
touched by the rule, inside a future PTT keying go with every limit as for any DUC stream, its
spectrum and key clicks the host's. Test: T-B10-59, the refusal on the reference model; the bench
check on a radio is in `analysis/radio-day-checklist.md`, "The release images". The design of the
ramp is an open item of the release path (`analysis/r1.0-pr-checklist.md` section 5, "The DUC CW
ramp").

## Consequences

- The text of B10.5a and of B10.5b items 1 to 3 on CWX stays, for the version that specifies the
  ramp; item 4 overrides it in every image built for a radio until then.
- A radio image's bench check includes a CWX paddle edge with break-in set and with break-in clear
  inside a PTT transmission: no SEND, no relay, no drive, `TX_STATE` never TX source 2
  (`analysis/radio-day-checklist.md`).
- The CWX rows, T-A3-11 and T-B10-51 among them, are judged on the emulator-only keying builds only,
  as emulator evidence; none counts for a radio go. Whether T-B10-51 stays in the keying stop's j5
  list is the gate's (it is emulator evidence there in any case).
- T-B10-59 is new: one test id more (613, against 612 on spec/draft).
