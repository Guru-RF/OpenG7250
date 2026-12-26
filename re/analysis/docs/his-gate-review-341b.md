# HIS gate review 341b: spec/draft cb9bdae7..fbedae9b (the leakage read with the HackRF at the port)

Verdict: **CLEARED**, no findings. Four notes (N1 to N4), none blocking; N1 to N3 are recommended additions before set-up (a).
Cleared spec/draft head: fbedae9b.

This is part b of review 341: openg7250 numbered it after tb's 341. openg7250 asked for the HackRF's protection without an attenuator to be checked in particular, since it survives no transmission.

## Range
- cb9bdae7 is an ancestor of origin/spec/draft fbedae9b. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed: analysis/operator-instruction-p-sen-3-leakage.md (rewritten), analysis/measurement-protocols.md, analysis/radio-day-checklist.md and spec/CHANGELOG.md. Nothing normative changes.
- Saved in .work/clean-room/r341b/.
- openg7250 reports ff ok, lint 0 of 609, trace 0 and scan clean.

## Scans
- Diff token scan hits: the analyser settings (kHz, MHz), the 50 MHz entry, and the bias codes as 0. These are bench terms.
- Message scan: no hits. stock, V1.0.1, V2.0.1, factory: 0.

## The HackRF's protection without the attenuator
- **Hard preconditions** are checked by the host and logged before every call for (a) or (b). Any one failing means no call and no rewiring:
  1. this firmware's measurement build is running, never the factory firmware;
  2. no P2 session and no other controller session, and the host's reads open none;
  3. the TX lock is closed (`tx` bit 4 = 0, the set incomplete; P-SEN-3 is itself missing from it);
  4. not armed, and no measurement flag;
  5. the safe state is confirmed.
- **Why that is enough in this firmware.** Every way it can key needs either the measurement flag (0105) or the TX lock open with an arm and a session (A1.12, A3). PTT, CW, the tune carrier and the measurement key all go through that key rule.
  - With no flag, `tx` bit 4 = 0, nothing armed and no session, none of them can key.
  - A reset makes it safer, not worse: the flag and the arm are not stored (0105 item 7), and the TX lock stays closed while the set is incomplete.
  - The CTRL interface is idle in this firmware (0023), so the head cannot key it either.
- **While the HackRF is on a port:** no keying, session, flag or arm by anyone. The bench condition of 0.2a does not apply until (c) is restored and ON8ST confirms it. The host stops and calls for (c) above −20 dBm, at a relay click, or at any change of `TX_STATE`, `TX_ARM_STATE`, a fault or a reset.
  - The −20 dBm stop catches an unexpected signal. It cannot protect against a key, which would already be too late, so the preconditions carry the protection.
- **The readings.** The HackRF's floor is read per band at the same settings with its input terminated. A band whose floor is not 10 dB below −90 dBm is an upper bound, named in the row, and step 2 uses it as read. The HackRF is uncalibrated, as ON8ST accepted. Choice (A) stands.
- **340 N3 and N4 folded in.** The decay row now says "after step 8". The fail-closed reading of choice (A) is written into protocol 4 step 1 and into the instruction. Both closed.

## Notes
- **N1 (physical keying sources, before (a)).** The preconditions are all firmware states. As a hardware layer that holds even if the radio ends up running other firmware, add one more precondition: the CTRL cable to the head disconnected (or the head off), and nothing connected to the main unit's rear PTT, KEY or SEND/ACC contacts. The host's PTT fixtures, if any, should be off. A fault or a mistaken flash then still has no keying source while the HackRF is on the port.
- **N2 (the HackRF itself).**
  - The host uses the HackRF in receive only, never in transmit. Its antenna-port power (bias tee) must be off, so it puts no DC onto the radio's port.
  - Its front-end amplifier should be off unless the floor needs it for a band, and the file should name it.
  - Add these settings to `equipment` and to the precondition log.
- **N3 (RF_PATH_TEST).** `RF_PATH_TEST` (0125, 0127) runs in the measurement build with the flag cleared and no P2 session (step 3b). Its test states move the T/R lines and relays, with the PA DAC in reset, so there is no RF. It should still be named among what nobody sends while the HackRF is on a port: this reading assumes the receive state, and a relay click is a stop anyway.
- **N4 (wording).** The radio-day list's summary of the preconditions (section 2) names the measurement build, no session, `tx` bit 4 = 0, nothing armed and the safe state, but not "no measurement flag". The instruction has it. Add it to the summary so the two agree.

## Clean-room
Bench procedure and ON8ST's decisions only. There is no hardware fact on the product side, no stock behaviour and no emulator internals.
