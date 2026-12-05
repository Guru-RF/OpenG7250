# 0109 — Closing M4

- Status: accepted (ON8ST, 2026-12-05, "accept every proposed decision as the answer sheet recommends", relayed by the openg7250 session); proposed 2026-12-01. From `analysis/m4-evidence.md` section 5, on a
  backlog request relayed by the openg7250 session.
- Date: 2026-12-01
- Builds on: 0007 (header: no TX before M3), 0036 (r1.0 implements TX), 0035 (freeze rule),
  0092 (closing M3, proposed), 0093 (P-SYS-1 gates the first key, proposed), 0094 (unit and
  board values, proposed).
- Question for ON8ST: does M4 close by your decision on the evidence below (yes = (a))?

## Context

Design note §6, M4 row: "TX via arm and P2 transmit bit, TX IQ, drive level, within all limits;
AetherSDR G7250 backend transmits". 0092 (proposed) says how M3 closes; nothing says how M4
does, or who closes it. `analysis/m4-evidence.md` lists the 50 v1.0 T-B10 tests: every one has
a bench body (tb/v1.1 28980de), 31 have catalogue target needs-radio, and 13 have a part the
reference model cannot run. 0092 item 3 already names checks that need RF (the "stuck" sensor
checks) and leaves them for later.

## Decision (proposed default, (a))

M4 closes by a decision of ON8ST, on this evidence:

1. On the reference model (TX unlocked on simulated Annex P values) and the emulator: every
   v1.0 T-B10 test passes, each on its catalogue target or, for a needs-radio target, on the
   reference model; a TX-locked test counts on the locked instance (as in
   `analysis/m3-evidence.md` section 6).
2. On the radio, with dummy loads on both antenna ports, after `tx` bit 4 = 1 and the gate of
   0093:
   - **P-PWR-2 measured**: the values of Table P-3 come from measurements on the radio with a
     margin (a board value under 0094 (b), fixed by a spec change), and the calibration set
     holds every value of the freeze rule (A1.12; 0035);
   - **keying with the per-band limit**: on every `tx_band` entry, with PTT and DUC I&Q, with
     CWX and with an ATU tune cycle, forward power at full drive stays within the limit in
     force *L* of that entry (A3.4c), read on an external power meter at the dummy load as well
     as from the radio; with *L* lowered by `LIMIT_FWD_POWER`, it follows;
   - **the limit drill**: each row of Table A3-2 that a bench can cause on the radio gives its
     action and recovery while keyed: SWR above S1 and S2 (a mismatched load), the supply
     outside its range (an adjustable supply), RF while not keyed, and the sensor plausibility
     checks of 0092 item 3 ("stuck" sensors);
   - the AetherSDR G7250 backend arms and transmits on the radio (design note §6, M4 row).
3. A list of what was not shown, for example the parts of `analysis/m4-evidence.md` section 4
   that only KEY (not in v1.0, 0030) or a second bench host would show.

The radio checks of item 2 stay within the limits of the build: no check raises a limit to
make a trip happen.

## Alternatives considered

- (b) M4 closes on the reference model and the emulator alone, and the radio checks of item 2
  become the release check of r1.0. M4 then says nothing about RF from the radio.

## Cost

- Bench time on the radio with dummy loads, a power meter, a mismatched load and an adjustable
  supply, after the measurements of P-PWR-2.

## Consequences

- Design note §6 (the M4 row) names the decision. No spec behaviour changes.
- `analysis/m4-evidence.md` becomes the list ON8ST closes M4 on, as `analysis/m3-evidence.md`
  is for M3.

## Sources

- Design note §6; spec A1.12, A3.4c, Table A3-2, B10, Annex P (freeze rule, Table P-3);
  `analysis/m4-evidence.md`; decisions 0007, 0035, 0036; 0092, 0093, 0094 (proposed).
