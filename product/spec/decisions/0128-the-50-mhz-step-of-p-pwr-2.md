# 0128 — The 50 MHz step of P-PWR-2 in a measurement build

- Status: accepted (ON8ST, 2026-12-06, "0128 (a)", relayed by the openg7250 session); proposed
  2026-12-06. From ctl's report while building protocol 5 (`measure pwr2-file`, ctl bcdf860), sent
  to this session with a copy to the openg7250 session.
- Date: 2026-12-06
- Builds on: 0079 (0 W at 50 MHz until P-PWR-2), 0084 (a band at 0 W is closed), 0087 (the AM
  field at 50 MHz), 0105 item 4 (the measurement build's caps: "50 MHz stays at 0 W until
  P-PWR-2"), 0123 (a band keys only with a confirmed TX filter bit); Annex P "Measurement build",
  Table P-1 P-PWR-2; `analysis/measurement-protocols.md` protocol 5 ("maximum power at 50 MHz").
- Question for ON8ST: may a measurement build key 50 MHz under the flag's cap, as on any other
  band, for protocol 5's 50 MHz step (yes = (a))?

Applied (2026-12-06, at acceptance): Annex P "Measurement build" (the cap in force at 50 MHz under
the flag); `analysis/measurement-protocols.md` protocol 5 (the 50 MHz step's bench rule).

Apply notes:
- fw (measurement build only):
  - While the flag is set, the cap in force at 50 MHz is the flag's cap, not the lower of the cap
    and the 50 MHz `tx_band` maximum (0 W before P-PWR-2). Every other band keeps the lower of the
    two. With the flag cleared, 50 MHz is closed as before (0084).
  - 50 MHz keys only with its TX filter bit confirmed (0123), like any band.
  - The record's 50 MHz entry, `GET_CONFIG` tag 8, the C-3 check against the persistent limit and
    every release build are unchanged: 0 W until P-PWR-2 is set by a spec change. The AM field
    follows the band maximum (0087), so it stays 0 W too.
- ctl:
  - `measure pwr --key --section 5` keys 50.1 MHz under the cap in force while the flag is set; the
    rule "no key at a 0 W band" stays for every other use.
  - The 50 MHz rows: the second harmonic read at every step; the cap raised only after the step
    below it has been read (point 4).

## Context

Protocol 5 measures P50, the maximum power at 50 MHz:
- keyed CW at 50.1 MHz into a dummy load, with the drive raised step by step under the cap;
- P50 is reached when the second harmonic reaches −43 dBc or the output compresses by 1 dB,
  whichever comes first, less 10 %.

P50 is a field of P-PWR-2, and it sets the 50 MHz `tx_band` maximum (0079).

But 0079 gives 50 MHz a maximum of 0 W until P-PWR-2 is set. 0105 item 4 takes the lower of the
flag's cap and the band's maximum, "so 50 MHz stays at 0 W until P-PWR-2". A band at 0 W is closed
(0084). So no build can key 50 MHz before P-PWR-2, and P-PWR-2's 50 MHz field needs that key.
The step cannot run. ctl's `measure pwr` keys no frequency at 0 W, so it refuses too, but the
firmware would refuse anyway.

0079 chose 0 W because 0 W was then the only value known never to exceed the hardware rating
(A3.4 rule 2). The same reasoning holds for the measurement build's caps: 5 W at first, raised
only between sessions after the external meter is read, with dummy loads and a spectrum analyser
on the bench (protocols 0.2, 0.3). The other bands step up to their maximum the same way.

## Decision (proposed default, (a))

1. In a measurement build, while the flag is set, the cap in force at 50 MHz is the flag's cap.
   The band's 0 W maximum from 0079 does not apply under the flag. Every other band keeps the
   lower of the cap and its maximum, as 0105 item 4 says.
2. 50 MHz keys only with its TX filter bit confirmed by protocol 0.7 (0123), like any band.
3. The record's 50 MHz entry, `GET_CONFIG` tag 8, the C-3 check and every release build stay as
   0079 says: 0 W until P-PWR-2 is set by a spec change. Only the measurement build's cap
   changes, and only under the flag.
4. Protocol 5 adds a bench rule for the 50 MHz step: the spectrum analyser reads the second
   harmonic at every step. A step stops at −43 dBc or at 1 dB compression, as written, and the cap
   is raised only after the step below it has been read.
5. ctl's `measure pwr --key` keys 50.1 MHz for `--section 5` under the cap in force, as on other
   bands.

## Alternatives considered

- (b) P50 from the factory firmware. Key 50.1 MHz on the factory firmware, through the
  controller, stepwise into a dummy load, and read the harmonic and the compression on the bench.
  No firmware change. But the drive and power steps are the factory firmware's, not under our
  cap, and the reading belongs to that firmware's chain.
- (c) P50 chosen, not measured: the 50 MHz rating from the product documents ([G7250-PUDX],
  [G7250-RIGPIX]: 90 W), less a margin, by a spec change, with the 50 MHz step dropped from
  protocol 5. Quick, but it rests on a sales figure and not on this radio's harmonic.
- (d) The step waits: 50 MHz stays at 0 W in r1.0. 6 m is then not offered for transmit. 5-c
  states AM 0 W.

## Cost

- Spec text: Annex P "Measurement build" (a sentence: 50 MHz under the flag's cap); 0105 item 4
  noted. No test text: the measurement build is not a release.
- Firmware: the measurement build's cap at 50 MHz from the flag, not from the record's 0 W.
- ctl: `measure pwr --key --section 5` at 50.1 MHz.
- Protocol 5: the bench rule of point 4.

## Consequences

- Spec Annex P "Measurement build"; `analysis/measurement-protocols.md` protocol 5.

## Sources

- Spec Annex P "Measurement build", Table P-1 P-PWR-2, A3.4 rule 2, B4.8; decisions 0079, 0084,
  0087, 0105, 0123; `analysis/measurement-protocols.md` protocol 5; ctl's report of 2026-12-06.
