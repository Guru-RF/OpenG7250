# HIS gate review 343: spec/draft 0725eaf8..b467302b

Verdict: **CLEARED**, no findings. Two nits (N1, N2), neither blocks. 340 N1 is closed as ON8ST decided; 340 N2 is closed.
Cleared spec/draft head: b467302b.

## Range
- 0725eaf8 is an ancestor of origin/spec/draft b467302b. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed: analysis/measurement-protocols.md (0.2a, 0.3), analysis/operator-instruction-p-sen-3-leakage.md, decisions/0105 (item 6's dated note) and sources.md (new entry [HACKRF-DOC]).
- Saved in .work/clean-room/r343/.
- openg7250 reports ff ok, lint 0 of 609, trace 0 and scan clean.

## Scans
- Diff token scan: one hit, "bias", for the HackRF's antenna-port power. A bench term.
- Message scan: no hits. stock, V1.0.1, V2.0.1, factory: 0.

## Content
- **340 N1 (ON8ST's word).** No cross-check is made. The HackRF's inaccuracy is "a known error margin, which the 100 W stop rule and the P-PWR-1 and P-SEN-1 values read with it carry". It is stated in 0.2a, in 0105 item 6's dated note and in the instruction. That is exactly the record I asked for in HANDOVER: the 100 W rule and the two unit values carry the margin. Closed as ON8ST decided.
- **340 N2.** 0.3 records the attenuator as 60 dB, 50 Ω, rated 100 W (ON8ST), and the HackRF's maximum input as −5 dBm. 100 W through 60 dB is about −10 dBm, 5 dB inside it. Above 5 W the HackRF's front-end amplifier is off and its gains low. Closed.
- **The new source [HACKRF-DOC].** It is a fit public citation:
  - it is the vendor's own public documentation (Great Scott Gadgets, hackrf.readthedocs.io, page en/latest/hackrf_one.html), with the version ("latest", read 2026-12-26), the section used, and who read it;
  - I checked the page myself on 2026-12-26. It says verbatim "The maximum input power of HackRF One is -5 dBm. Exceeding -5 dBm can result in permanent damage!" and "In theory, HackRF One can safely accept up to 10 dBm with the front-end RX amplifier disabled", followed by a warning that a software or user error could enable the amplifier, and "It is better to use an external attenuator than to risk damage."
  - The Features list says "software-controlled antenna port power (max 50 mA at 3.0 to 3.3 V)".
  - The entry quotes these faithfully, including "in theory". It is not a source about the radio, so D1 and the HIS rules do not apply; it is equipment data.
- **The margins.** The bench rests on the conservative −5 dBm figure, not on +10 dBm, which is right.
  - For information: 100 W through 60 dB depends on the attenuator's actual loss, and the 100 W itself is read on the HackRF with ON8ST's accepted error margin. So the 5 dB of input margin and the meter's error share the same few dB. The radio's PA rating bounds what it can actually produce.
- **Clean-room.** Equipment and bench procedure only. There is no hardware fact about the radio and no stock behaviour.

## Nits
- **N1.** 0.3's row says "about +10 dBm with its front-end RX amplifier off" without the documentation's "in theory" and its warning about the amplifier being enabled by mistake. The sources entry keeps "in theory". Add it to the row as well, so nobody reads +10 dBm as a working limit.
- **N2.** The instruction says the HackRF at the bare port "must stay below −5 dBm ... the stop at −20 dBm keeps it there." The −20 dBm stop catches a slowly rising or unexpected signal. A key would jump past −5 dBm before any stop could act, so what keeps the input there is the seven preconditions (no keying source). Suggested wording: "the preconditions keep it there; the stop at −20 dBm catches an unexpected signal well before −5 dBm."
