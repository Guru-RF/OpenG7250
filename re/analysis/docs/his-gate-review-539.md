# HIS gate review 539: spec/draft 955e7845..c8ce5f58 (the DUC CW ramp item; the radio-day note on 040ac513)

Verdict: **FINDINGS**, one (F1, on c8ce5f58).
- 0248cd14 is cleared. The cleared spec/draft head moves to 0248cd14.
- c8ce5f58 waits on F1.
- My choice on spec's held 5fcf7e76 is at the end.

## Range
- 955e7845 (cleared in 514) is an ancestor of origin/spec/draft c8ce5f58. Two commits, no merges.
- Authors are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+39): analysis/r1.0-pr-checklist.md and analysis/radio-day-checklist.md.
- spec reports ff, lint 0 of 609 and trace 0.
- Saved in .work/clean-room/r539/.

## Scans
- Diff token scan: no hits. Message scan: "HIS-12", a cleared HIS name.
- stock, V1.0.1, V2.0.1, factory: 0.

## 0248cd14, checklist 5 "The DUC CW ramp": cleared
The item is open as I asked. It covers:
- the shape and bandwidth with its source;
- where the ramp is formed (DUC samples, or the hardware CW path, HIS-12 open for byte 17);
- its level against the drive and 0085's cap, and A3.4c's PEP on the ramped waveform;
- its place in the key sequence (A3.9a item 4) and the 50 % points of B10.5a;
- an element cut short (the PTT release with break-in clear, the 1 s cap, every other unkey, against `t_rf_off`);
- the blanking after a trailing ramp (Table A3-2, A3.9a item 6);
- its tests.

It is open until spec, fw, the gate and ON8ST's word. Byte 17's 5 to 10 ms (8 ms default) is cited from Table B10-1 as spec's own. No HIS or stock value is added.

## c8ce5f58, the radio-day note: F1
**F1. The note states the gate's clearance without its precondition.** My answer (29 Dec, relayed) set two conditions for a non-keying bench install of 040ac513's release images:
1. **A host pin from fw-m4** that FactsPending refuses each key path (PTT, the network key, CWX, `ATU_TUNE`) before any output moves;
2. the bench check right after the install.

The note has (2), and it is good: unarmed and armed, PTT with and without DUC I&Q, CWX with break-in set and inside a PTT with break-in clear, `ATU_TUNE`, nothing on the DG-503 or HackRF, no relay, no SEND, TX_STATE bit 0 at 0, TX source 0, any output stops the day. But it says "Cleared" with (1) missing, and no gate review has cleared the install yet.

**Fix:** "Cleared only for a non-keying install ..., once fw-m4's host pin that FactsPending refuses every key path before any output moves is gate-reviewed (the gate's view, 2026-12-29)". Then my review of that pin clears the install, and the note can cite that review.

## My choice on 5fcf7e76 (B10.5b item 4, decision 0155, held local)
**(b): refuse CWX in every image built for a radio.** The emulator keying builds keep CWX, so the CWX rows (T-A3-11, T-B10-51's CW cases) stay exercised.

Under (a), the shared keyer, limit and unkey code around CW would lose its only evidence before the ramp exists, and T-B10-51 could not pass on any keying build. Under (b) it stays in the list, and its CW cases are emulator-only evidence, as item 7 already is. The rule's text is right as drafted: no key, element, relay, SEND, bias or drive; not latched; TX source never 2; inside a PTT with break-in clear a CWX element forms no RF.

Conditions for (b):
1. **One gate.** The refusal is a single admission point in the firmware for every CWX request, with the emulator builds' exception the only feature-dependent line. fw-m4 has a host test that the radio build refuses, and that a PTT right after a refused CWX keys normally on the model (not latched).
2. **The twin's one difference.** For a future keying set (my (B)), its emulator twin then differs from the radio build by the output sinks **and** this one gate. That is named in the twin's diff as the only exception, with the gate's line shown.
3. **A refusal row: yes.**
   - A tb row ("CWX refused until the ramp", under B10.5b item 4) judged on the model: no key, no SEND, no relay, no drive, not latched, TX source never 2.
   - On the radio bench, the note's CWX checks.
   - On the emulator, no image carries the gate under (b), so the row there is "not judged".
4. **Host CW as DUC I&Q under PTT** is a PTT transmission. It falls inside a future PTT keying go (B), with every firmware limit as for any DUC stream (the caps, PEP, the timeouts). It is not CW, and the refusal does not touch it. Its spectrum and key clicks are the host's, and spec should say so in one line beside item 4.

   It is not inside the current install, which keys nothing.

spec.a310-dl1 (780442d7) comes as its own review when pushed.

## Clean-room
Spec text and bench conditions. No stock behaviour.
