# HIS gate review 342: spec/draft fbedae9b..0725eaf8

Verdict: **CLEARED**, no findings. 341b N1 to N4 are closed.
Cleared spec/draft head: 0725eaf8.

## Range
- fbedae9b is an ancestor of origin/spec/draft 0725eaf8. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed: analysis/operator-instruction-p-sen-3-leakage.md (+11 -3), analysis/radio-day-checklist.md and analysis/measurement-protocols.md (0.2a). Nothing normative changes.
- Saved in .work/clean-room/r342/.
- openg7250 reports ff ok, lint 0 of 609, trace 0 and scan clean.

## Scans
- Diff token scan hits: "bias tee" and "bias". These are the HackRF's antenna-port power, a bench term.
- Message scan: "bias", the same. stock, V1.0.1, V2.0.1, factory: 0.

## Content
- **341b N1: precondition 6, the physical layer.** It "holds whatever firmware runs", and ON8ST confirms it with each rewiring call:
  - the CTRL cable to the head disconnected, or the head off;
  - nothing on the rear PTT, KEY or SEND/ACC contacts;
  - the host's PTT fixtures off.

  It is in the numbered list, so "if any one is not met, there is no call and no rewiring" covers it. Closed.
- **341b N2: precondition 7, the HackRF.**
  - Receive only, with its antenna-port bias tee off (no DC onto the radio's port).
  - The front-end amplifier off unless a band's floor needs it, and then on for that band only, named in the row.
  - Both are recorded in `equipment` and in the precondition log.

  The amplifier on for a band while the radio is unkeyed carries no risk beyond what the preconditions already exclude. Closed.
- **341b N3: RF_PATH_TEST.** It is now named among what nobody sends while the HackRF is on a port without the attenuator, with the reason (no flag or session needed, it moves the T/R lines; 0125). 0.2a and the radio-day list say the same. Closed.
- **341b N4: the radio-day summary.** It now names no measurement flag, the CTRL cable, the rear contacts, the PTT fixtures and the bias tee. It agrees with the instruction's seven preconditions. Closed.
- **Clean-room.** Bench procedure only. There is no hardware fact on the product side and no stock behaviour.
