# 0105 — Keyed measurements before the calibration set is complete

- Status: accepted (ON8ST, 2026-12-05, "accept every proposed decision as the answer sheet recommends", relayed by the openg7250 session); proposed 2026-11-30. On a g7250ctl question (CALIBRATION.md, ctl/main
  0541aaf), relayed by the openg7250 session.
- Date: 2026-11-30
- Builds on: 0035 (freeze rule), 0036 (r1.0 implements TX; `NOT_CALIBRATED`), 0039 (calibration
  set, `tx` bit 4), 0060 and T-B6-28 (a test build for the P-RX-2 capture), 0076 (test builds for
  radio drills); 0094, 0095 (proposed).
- Question for ON8ST: are the keyed calibration steps run only with a measurement build, under
  the conditions below (yes = (a))? The command's code and payload (item 3) were added on
  2026-11-30, and the drive cap in the payload (items 3 and 4) on 2026-12-01, after 0105 went on
  the list.

## Context

Several values of Annex P can only be measured with RF on: P-PWR-1 (drive to power), P-PWR-2
(the limit values that need RF, such as `P_min` and the 50 MHz rating), P-PWR-3, P-PWR-4, P-SEN-1
(detector laws), P-SEN-2 (response of the power detectors), P-SEN-3 (leakage with all-zero
samples), P-RF-2, P-RF-3, P-TIM-1, P-TIM-2, and the RF checks of P-ATU-1. Keying needs `tx` bit 4,
and bit 4 needs every value of the freeze rule, these included (A1.12 item 3). So a release
firmware can never measure them. The spec already allows a test build on the radio for the
P-RX-2 capture (0060, T-B6-28) and for the drills (Annex P, drill F3: "Test builds are accepted for
a radio drill ... not for a conformance test").

## Decision (proposed default, (a))

1. **A measurement build.** The keyed steps run only with a measurement build. It is built from
   the same sources as a release, with one build switch that a release never sets:
   - its `fw_version` carries the beta byte non-zero (discovery byte 23, B3) and its version
     string ends in `-measure`, so a host and the log show it (the version string is replaced by
     fw's start lines: addendum of 2026-12-07 below);
   - it is never packaged as a release and never confirmed as a trial (A1.8): after the session it
     is replaced by a release build.
2. **What it changes.** Only the arm condition `NOT_CALIBRATED`: in a measurement build an arm
   is also accepted while the measurement flag of item 3 is set. Every other condition of B10.2
   and A3.1a, and every limit of Table A3-2 that has a value, stays in force.
3. **The operator's flag.** An authenticated management command sets the measurement flag
   (A1.10); a measurement build alone knows the command, and a release answers it as an unknown
   command. Setting it is refused while a P2 session runs, so it is constant within a session, as
   `tx` bit 4 is (B4.7). The flag is held in RAM only: every reset, session end and fault entry
   clears it. Setting it is logged with the source and the cap.
   **The command** (amended 2026-11-30, before acceptance, on a g7250ctl question: the first text
   named no code and no payload). `SET_MEASUREMENT_FLAG`, code 0x0070, authenticated:
   - request: the power cap (u32, mW PEP, MSB first, B2.5), then the drive cap (u8, on the scale
     of the P2 drive level, 0–255; item 4); a power cap of 0 clears the flag; any length other
     than 5 gets 17 (A1.4 "Malformed payload");
   - reply: the power cap in force (u32, mW; 0 with no flag), then the drive cap in force (u8);
   - a first drive cap above 25 after a reset gets 48 and changes nothing;
   - a first cap above 5 000 mW after a reset, or a cap above the highest `tx_band` maximum, gets
     48 and changes nothing; on each band the cap in force is the lower of the cap and that band's
     maximum (item 4), so 50 MHz stays at 0 W until P-PWR-2;
   - refused with 57 while a P2 session runs (item 3) and with 50 while armed or keyed;
   - a release build answers 16 (unknown command), whatever the payload.
4. **The power cap.** The flag carries a forward-power cap, at most 5 W PEP at the first setting
   after a reset. The operator may raise it in later settings (a new flag, between sessions) up to
   the `tx_band` maximum of the band (Table A3-0), never beyond. The cap acts as a persistent C-3
   power limit on every band (Table A3-3, A3.4c), through the drive (0085) and the closed loop.
   **The drive cap** (sharpened 2026-12-01, before acceptance, on a question from ctl and tb: the
   first text said the drive "is capped at 10 % of full scale until the operator raises it", and
   named no way to raise it). While the stored set holds no P-PWR-1, the radio cannot turn the
   power cap into a drive. So the flag also carries a drive cap, and the drive in force is the
   lower of the host's drive level (byte 345), the reduced drive of `REDUCE` (0086) and the drive
   cap. At the first setting after a reset the drive cap is at most 25, which is 10 % of full
   scale. The operator raises it only by a later setting, between sessions, after reading the
   external meter at the cap in force, up to 255. Once the stored set holds P-PWR-1, the drive cap
   is not applied: 0085 caps the drive from the power cap at every key.
5. **Provisional limits.** Values not yet measured take a provisional value built into the
   measurement build, each stricter than any expected final value: SWR `UNKEY` above 2.0 (S2);
   PA temperature `UNKEY` at 60 °C (T3) on the raw NTC word through a conservative law; maximum
   continuous TX time 30 s; the keyed timeout as usual. Where a provisional value cannot be judged
   (no sensor law yet), the limit is not available, and the cap of item 4 stays at 5 W until it is.
6. **Bench conditions** (the operator's duty, stated in CALIBRATION.md, as for drill F3): a dummy
   load rated for the cap on the antenna port in use and a dummy load on the other; an external
   wattmeter in line; the operator at the bench for every keyed step; no antenna connected.
   *Dated note (ON8ST, 2026-12-26, relayed by the openg7250 session):* on the reserved radio bench
   of the first radio phase (`analysis/measurement-protocols.md` 0.2a: RF port 1 through a 60 dB
   attenuator, 100 W, into a HackRF; port 2 a 100 W dummy load; no antenna), the HackRF reading
   through the attenuator replaces the external wattmeter, also for absolute power values (the
   meter of item 4 included), without a separate calibration; ON8ST accepts its accuracy. No
   cross-check of the reading is made: its inaccuracy is a known error margin, which the 100 W stop
   rule and the P-PWR-1 and P-SEN-1 values read with it carry (ON8ST, 2026-12-26; gate review 340
   N1). On any other set-up this item stands as written.
   *Dated note (ON8ST, 2026-12-26, relayed by the openg7250 session):* an SWR and power meter
   stays in line on that bench between RF port 1 and the attenuator (1 to 60 MHz, 200 W, rated to
   stay in line continuously; calibration and stated accuracy not known yet). A one-time
   comparison per band and level, before any step above 5 W, records its reading beside the
   HackRF's (`analysis/measurement-protocols.md` 0.2a). Until ON8ST states the meter calibrated
   with a stated accuracy it is a cross-check only (a large disagreement stops the step and is a
   question) and the HackRF's known error margin stays as decided; once calibrated, the meter is the
   reference and the HackRF readings get the recorded correction. The bench condition and the
   power rules are unchanged, never above 100 W.
   *Dated note (ON8ST, 2026-12-26, relayed by the openg7250 session):* the meter is a Nissei
   DG-503 (1.6 to 60 MHz, 0 to 200 W, ±5 %, insertion loss under 0.1 dB, 50 Ω; [DG503-SM]), and
   ON8ST makes it the reference: the HackRF readings get the comparison's correction (same or
   nearest band, nearest level); the uncertainty is the maker's ±5 % between 14 and 50 MHz near
   high power, larger and not stated at 1.8 and 3.5 MHz and at low power, in place of the HackRF's
   known error margin of the first note (the manual gives ±5 % flat; the 14 to 50 MHz figure is
   the spec's conservative reading of its calibration points and its 28.5 MHz, 100 W alignment,
   and "larger" holds below 14 MHz; gate review 346 N1, N2). A disagreement above 3 dB, or an offset changing by more
   than 3 dB between levels on one band, stops the step and is a question.
7. Values measured with it go into the calibration set (unit values) or into Table P-1 by a spec
   change (board values, 0094), as any measured value; nothing of the flag or the cap is stored.

## Addendum (ON8ST, 2026-12-07, "(1)", relayed by the openg7250 session)

No version string of this firmware can end in `-measure`: `IDENTIFY` and discovery carry numeric
versions (`IDENTIFY` tag 4, MAJOR.MINOR.BUILD), and the image header's revision is 16 bytes
(fw-m2's end-to-end check of the measurement path, 2026-12-06). Item 1's first point therefore
reads: a measurement build carries the beta byte non-zero (discovery byte 23, B3), as before, and
shows itself in the log: at every start it logs "measurement build: P-RF-2 <hex|none> P-RF-3
<hex|none>" and "measurement build: chain A bits ...", which a host reads through `READ_LOG`
(A1.7). Those lines, with byte 23, are what shows that a measurement build with 0.7's values runs
(`analysis/radio-day-checklist.md` section 4.5; protocols 0.1). No firmware change: fw logs both
lines already (fw/v2-m1 0bb3282). Applied: Annex P "Measurement build".

## Alternatives considered

- (b) Provisional values in the calibration set, marked provisional, giving `tx` bit 4 = 1 with a
  cap in a release build. It puts a measurement path into release firmware, and `tx` bit 4 would no
  longer mean "calibrated".

## Cost

- One build switch and one management command in measurement builds only.
- A CALIBRATION.md section for the bench conditions and the order of the steps.

## Consequences

- Spec Annex P (a paragraph "Measurement build (0105)", after "P-RX-2 route"), A1.12 item 3
  (bit 4 unchanged; the measurement flag named as the only exception, in measurement builds),
  B10.2 item 3 (the same exception), Table A1-2 (the command, measurement builds only).
- Tests: a release build answers the command as unknown; on the reference model in measurement
  mode, an arm without a calibration set is accepted with the flag and refused without it; the
  flag is gone after a `RESTART`; the cap holds.

## Sources

- Spec A1.8, A1.10, A1.12, A3.4c, B3, B4.7, B10.2, Table A3-0, Table A3-2, Table A3-3, Annex P;
  decisions 0035, 0036, 0039, 0060, 0076, 0085; 0094, 0095 (proposed); ctl CALIBRATION.md as
  relayed.
