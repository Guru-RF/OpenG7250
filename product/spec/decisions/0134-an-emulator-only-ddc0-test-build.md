# 0134 — An emulator-only DDC0 test build

- Status: accepted (ON8ST, 2026-12-10, (a), relayed by the openg7250 session); proposed
  2026-12-10. From fw-m4's note, relayed by the openg7250
  session; reading by this session the same day.
- Date: 2026-12-10
- Builds on: 0042 (DDC0 not offered until the FPGA configuration frame is understood), 0060
  (P-RX-2 from the unit's factory calibration, confirmed on the radio), 0035 (freeze rule), 0129
  (an emulator-only test build that keys: its guards), 0104 item 4 (a test build's own trigger),
  0109 (closing M4), 0130 (`rx_lost`, `rx_late`); B6.1, B11.7, Annex P (P-RX-2; "the configuration
  frame of P-RX-2 may hold a transmit enable"); [HIS] HIS 80 (the FPGA bus, F4-Q1).
- Question for ON8ST: may fw build an emulator-only DDC0 test build, with an emulator bus permit
  and a simulated P-RX-2 taken from the cleared HIS, under 0129's guards, so that the DDC0 tests
  of B11.7 run on the emulator before the radio days (yes = (a))?

## Context

DDC0 is offered on no image of the firmware today. Two things are missing:
- the FPGA bus permit: the bus timing is open ([HIS] HIS 80, F4-Q1), so the firmware keeps the
  bus gate closed and drives none of PE0–PE10 (B2.3; 0042);
- P-RX-2, the FPGA configuration frame (command 0x01): its route is a capture on the radio,
  confirmed there (0060; RUNBOOK steps 1–2), and until it is set DDC0 is not offered (B6.1;
  0042).

So the DDC0 rows of B11.7 have no firmware run on the emulator: T-B11-05 (only whole packets lost
under an overrun, the gap shown, bit [0]), T-B11-17 (no skip and no mixed packet across a retune,
a rate change, a key or an unkey), T-B11-18 (`rx_lost`, `rx_late`). They run on the reference
model only, and on the firmware first on the radio, after steps 1–2.

fw-m4 notes that the emulator could run them if a test build had an emulator bus permit and a
simulated frame. That is 0129's shape for transmit: a build that differs from the release only
by a feature, used on the emulator, never a product.

The frame needs care. Annex P says the configuration frame "may hold a transmit enable" ([HIS]
HIS 80). A simulated frame on a real radio, with a bus timing nobody measured, could therefore
do more than receive. The guard has to hold however the image reaches the chip, as for 0129.

Clean room: the simulated frame and the bus permit's timing come only from what the cleared HIS
states (HIS 80, including what it records as observed on the emulator), passed through the gate.
No product-side session reads the emulator, its sources or a capture to get them.

## Decision ((a), accepted 2026-12-10)

1. **The build is allowed, on the emulator only.** An `emu-ddc0` feature, the build's own
   (0104 item 4), never in `out/`, never in `SHA256SUMS`, never a release or a measurement build,
   which have no path to it; the product image check refuses an image that holds it.
2. **Its two simulated values.**
   - The bus permit: the bus timing the cleared HIS states for the emulator (HIS 80). The gate
     opens only while the emulator's identity is present, checked in the bus path itself, not
     only at boot, as 0129 checks it in the key path.
   - P-RX-2: a simulated frame from the 0x01 bytes the cleared HIS records (HIS 80), with the
     transmit enable cleared, whatever the HIS records for it. It is a value of the build, not of
     a calibration set, and never enters a unit's set.
3. **The guard, as 0129 item 2.** The emulator's identity checked in the bus path; with it absent,
   the gate stays closed and the build logs why. The image header marks it a test image and its
   start log names it. The boot and update paths refuse it outside the emulator where they can.
   The FPGA DUC stays closed (no TX path in this build).
4. **What it counts for.** Its runs are emulator evidence for T-B11-05, T-B11-17 and T-B11-18
   (and the other DDC0 tests that judge the stream, not the air), each run named with the
   commit, the feature and the simulated values. They never count for P-RX-2, for T-B6-28 or
   for any test that needs the radio's own frame or the air (T-B3-15's frequency, T-B6-08).
5. **Spec text, if accepted:** Annex P gains an "Emulator DDC0 build" paragraph like the
   "Emulator keying build"; T-B11-05, -17 and -18 name the build for their emulator run.

## Alternatives considered

- (b) No build: T-B11-05, -17 and -18 run on the reference model until the radio days, and on the
  firmware only after RUNBOOK steps 1–2 set P-RX-2. Nothing to build or guard; the firmware's
  DDC0 path (the loss rule, the skip at a host's command, the counters) is first run on the radio.
- (c) A host-side run instead: fw's host tests drive the DDC0 path with a simulated sample
  source and no bus, and tb's reference model stays the conformance run. Cheaper than (a), with
  no image to guard, but it never runs the image, its interrupts or the CH394Q path, which is
  where an overrun happens.
- (d) (a) with an arbitrary simulated frame, like the reference model's (`simulated_prx2`), and
  no HIS input: no gate step, but the emulator need not answer an arbitrary frame with samples,
  so the runs may prove nothing.

## Recommendation

(a). The B11.7 rules that changed this week (the loss rule and its estimate, the skip at a host's
command, the counters) live in the firmware's interrupt and CH394Q path, which only an image run
shows; (c) does not reach it and (b) leaves it to the radio days, where a failure costs a radio
session. The risk of (a) is the frame's transmit enable and an unmeasured bus timing on a real
radio, and the guard of 0129, checked in the bus path, with the transmit enable forced clear,
covers it. If the cleared HIS holds no usable 0x01 bytes or bus timing for the emulator, (a)
cannot be built, and (c) is the fallback until it does.

## Cost

- (a): fw-m4 the feature, the identity check in the bus path, the frame with the transmit enable
  forced clear, the header mark and start line, and a host test that a release and a measurement
  build lack the feature; the RE side through the gate: the HIS 80 values the build needs, if the
  cleared HIS lacks them; emu: an identity the firmware reads; tb: the three rows on the build;
  spec: one Annex P paragraph and three test rows.
- (b): none now; the emulator half of three tests waits for the radio days.
- (c): fw-m4 a host fixture for the sample source; no image, no guard, no spec text.
- (d): as (a) without the HIS step, with a risk that the run shows nothing.

## Consequences

- If (a) is accepted: the spec text of item 5; `analysis/r1.0-status.md` names the build's runs
  for M1's emulator column. Until a decision, DDC0 stays offered on no image (0042), and the three
  tests stay on the reference model.

## Sources

- Spec B2.3, B6.1, B11.7, Annex P (P-RX-2, "Emulator keying build"); Annex X3 T-B11-05, T-B11-17,
  T-B11-18, T-B6-28; decisions 0035, 0042, 0060, 0104, 0109, 0129, 0130; [HIS] HIS 80 (F4-Q1);
  fw-m4's note relayed by the openg7250 session (2026-12-10).
