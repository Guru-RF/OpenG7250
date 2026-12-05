# 0114 — Return to stock over the network in r1.0

- Status: accepted (ON8ST, 2026-12-05, "accept every proposed decision as the answer sheet recommends", relayed by the openg7250 session); proposed 2026-12-01. From the answer sheet item 52 (S1, fw's check of
  the release notes against the firmware as built), on a backlog request relayed by the openg7250
  session.
- Date: 2026-12-01
- Builds on: 0024, 0025, 0028 (installation and return to stock), A1.8a item 3 (the streaming
  installation and its gate), P-SYS-5 (drill F1).
- Question for ON8ST: does r1.0 ship without the streaming installer, with the deviation named in
  the spec and the release notes, so that the return to stock goes through the controller only in
  r1.0 (yes = (b))?

## Context

A1.8a item 3 asks the firmware to accept an owner-supplied stock Main image with the "foreign
image" flag, and to hand over to an installer in RAM that writes it. Until drill F1 has shown
P-SYS-5, a foreign `UPDATE_BEGIN` gets 56 ("Gate"). r1.0 as built (fw/v2) has no streaming
installer: a foreign `UPDATE_BEGIN` gets 56 whatever F1 shows. So r1.0 meets A1.8a item 3 only
while F1 has not passed, and differs from it after.

The way back is still there: the vendor's update path through the controller is intact, and r1.0
never writes the vendor bootloader or the option bytes (A1.8a item 1). It is the recovery path in
any case.

## Decision (proposed default, (b))

1. r1.0 does not include the streaming installer of A1.8a item 3. In r1.0 a foreign
   `UPDATE_BEGIN` gets 56 whether F1 has passed or not, and the return to stock goes through the
   controller's vendor path (A1.8a items 1 and 9).
2. A1.8a item 3 gains a sentence naming this. The installer stays specified for a later release,
   with its gate unchanged, and the release notes say so (`analysis/release-notes-r1.0-draft.md`
   4.4).
3. `IDENTIFY` and every other command are unchanged: the installer's states (tag 10) are not
   reached in r1.0.

## Alternatives considered

- (a) Build the installer before r1.0, as A1.8a item 3 asks. It gives the owner a way back without
  the controller, but it is large work, and its risk sits in the one path that erases the
  application area. It can only be shown on the radio after F1.
- (c) Remove the streaming installation from the spec altogether. That loses the decided design of
  0028 for later releases.

## Cost

- (b): one sentence in A1.8a item 3, and the release notes. No firmware change: fw/v2 already
  answers 56.
- (a): the installer in fw (RAM installer, write session, sector writes, hash check), and its
  tests on the reference model and the emulator before the radio.

## Consequences

- Spec A1.8a item 3 (a sentence on r1.0); `analysis/release-notes-r1.0-draft.md` 3.1 and 4.4
  follow.
- Tests:
  - under (b), T-A1-61 (56 before F1) holds for r1.0 after F1 too;
  - T-A1-52, T-A1-54, T-A1-55, T-A1-60 and T-A1-62 (the streaming installation) stay in the spec,
    but they apply to a release with the installer, not to r1.0;
  - T-A1-58 (the F1 gate simulated open) is the same: for that later release.
  - Under (a), all of them apply to r1.0.

## Sources

- Spec A1.8a items 1, 3 and 9, P-SYS-5; decisions 0024, 0025, 0028; fw's check of the release
  notes (S1, relayed 2026-12-01); `analysis/on-answer-sheet.md` item 52.
