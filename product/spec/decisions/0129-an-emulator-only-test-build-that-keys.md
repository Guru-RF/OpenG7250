# 0129 — An emulator-only test build that keys

- Status: accepted (ON8ST, 2026-12-09, "akkoord met al je voorstellen": (a), relayed by the
  openg7250 session); proposed 2026-12-08. From fw-m3's S2-6 (the keyed emulator tests of the
  run-time TX path), relayed by the openg7250 session; reading by this session the same day.
- Date: 2026-12-08
- Builds on: 0035 and 0096 (transmit locked until the set holds the freeze rule), 0094 (b) (board
  values fixed by a spec change and built in), 0104 item 4 (a test build's own trigger, absent
  from a release), 0105 (the measurement build and its start lines), 0076 (test builds in the
  radio drills), 0093 (the gate before the first key), 0109 (closing M4), 0115 (a) (the run-time
  TX path in r1.0); Annex P (freeze rule, Table P-1), A1.12 item 3; `analysis/m4-test-needs.md`
  section 1 (E-BUILD, E-PINS, E-GO), `analysis/m4-evidence.md`.
- Question for ON8ST: may fw build an emulator-only test build that keys on simulated values, with
  the guards below, and do its keyed emulator runs count for item 1 of 0109 (yes = (a))?

Applied (2026-12-09, at acceptance, 9a15d57): Annex P "Emulator keying build" and drill F3's line;
`analysis/m4-test-needs.md` section 1 (E-BUILD, E-PINS, E-GO); `analysis/m4-evidence.md` section 7.
Since then: the rules shared with 0134 under Annex P "Emulator test builds", `emu-keys` named, and
the emulator tests that need the TX path naming it (b4b9290, bfa28b0); section 7's simulated
values and pin facts (1657c2c, 2aa22ac).

## Context

The keyed tests of M3 and M4 on the emulator (T-A3-21, -69, -70, -71, -75, -76, T-B10-13; T-B10-02,
-04, -05, -20 with a simulated set) need a firmware that keys. A release build keys only when:
- the stored set holds every unit value of the freeze rule (A1.12 item 3; E-SET);
- the build holds every board value of the freeze rule, fixed in Table P-1 by a spec change
  (0094 (b); E-BUILD); fw/v2-m1 holds none today;
- fw's key sequence has the HIS pin facts it needs (E-PINS), all open in HIS 85 and HIS 80;
- ON8ST has given the go for keying, which fw keeps as an assert in its key path (E-GO).

`analysis/m4-test-needs.md` section 1 already says an emulator run of the keyed tests needs a test
build with simulated board values and pin facts, and a build without the E-GO assert. T-A3-76 is
written for simulated P-RF-2 and P-RF-3 on the emulator. The reference model already runs TX
unlocked on simulated Annex P values, and 0109 item 1 counts that.

fw-m3 proposes a build feature, `emu-keys`, modelled on `test-fill-store` (0104 item 4): simulated
pin facts and simulated board values of the freeze rule, never in `out/`, its text kept out of
product images, built as a check only, with the FPGA gate closed (no DUC RF). On a real radio such
a build would move the T/R lines and the bias.

No spec text forbids a test build. But the freeze rule exists so that a radio keys only on values
measured on it and pin meanings the HIS has cleared. A build that holds simulated values and pin
facts and runs on a real radio would unlock transmit on values nobody measured. A guard is
therefore needed, and it must hold however the image reaches the chip, an SWD flash included.

0076 says, in Annex P's drill F3: "Test builds are accepted for a radio drill (as for F1 and F2),
not for a conformance test." That line is about the radio drills. It does not speak of an
emulator test build, but it is close enough to need a reading.

## Decision ((a), accepted 2026-12-09)

1. **The build is allowed, on the emulator only.** A test build with simulated board values and
   simulated HIS pin facts may key on the emulator. Its rules follow 0104 item 4: the feature is
   the build's own, outside the network interface, and fw names it beside the store map. It is
   never in `out/`, never in `SHA256SUMS`, and never a release or measurement build. A release
   and a measurement build have no such feature and no path to it.
2. **The guard.**
   - It keys only when the emulator's identity is present, checked in the key path itself (fw's
     `BoardRf::key` or its equivalent), not only at boot. With the identity absent, it keys
     nothing and logs why.
   - Its image header marks it a test image, and its start log names it, like the measurement
     build's start lines (0105 addendum), so that a host and the log show which build runs.
   - The boot and update paths refuse it outside the emulator where they can. This does not
     replace the key-path check, because an SWD flash passes neither path.
   - The FPGA gate stays closed (no DUC RF). It is a further layer, not a substitute for the
     key-path check.
3. **Evidence for M4 (0109).**
   - The build's keyed emulator runs count for 0109 item 1, as the reference model's runs on
     simulated Annex P values do.
   - `analysis/m4-evidence.md` names each such run: the commit, the `emu-keys` feature, the
     simulated values used, and that a release build differs only by the feature.
   - They never count for 0109 item 2: the values measured on the radio, keying within the limit,
     the limit drill and the backend on the radio need a release build on the radio, after 0093.
4. **0076's line** ("Test builds are accepted for a radio drill ..., not for a conformance test")
   is read as speaking of the radio only: no test build runs a conformance test on the radio.
   An emulator test build under this decision is not covered by it.

## Alternatives considered

- (b) No test build: the keyed emulator tests wait until the release build holds measured board
  values and the cleared pin facts, after the radio days. M4's item 1 is then shown on the
  reference model only for these tests, and the firmware's key path is first run on the radio.
- (c) The build is allowed, but its runs are not evidence for M4: they serve fw's own checks
  only, and item 1 rests on the reference model and on the release build's runs on the emulator
  after the radio days.
- (d) The guard by the header mark and the boot and update paths only, without the key-path
  check. Simpler, but an SWD flash of the test image on a radio would key.

## Cost

- Spec text: none. The spec's behaviour is unchanged; the decision governs a build that is never a
  product.
- Firmware (fw-m3): the `emu-keys` feature, the key-path check of the emulator's identity, the
  header mark and the start log line; a host test that the feature is absent from a release and
  a measurement build, and that with the identity absent it keys nothing.
- Emulator: an identity the firmware can read, absent on the radio.
- tb and emu: the keyed tests run on that build; `analysis/m4-evidence.md` names the runs.

## Consequences

- Applied as above. The keyed emulator runs on the build are listed in `analysis/m4-evidence.md`
  section 7; none yet.

## Sources

- Spec Annex P (freeze rule, Table P-1, "Measurement build", drill F3), A1.12 item 3; decisions
  0035, 0076, 0093, 0094, 0096, 0104, 0105, 0109, 0115; `analysis/m4-test-needs.md` section 1;
  `analysis/m4-evidence.md`; T-A3-76; fw-m3's proposal S2-6 relayed by the openg7250 session
  (2026-12-08).
