# 0150 — A simulated P-RF-3 in mode 0 for an emulator build

- Status: accepted (ON8ST, 2026-12-22, (a), relayed by the openg7250 session); proposed
  2026-12-22. From fw-m4's and tb's finding, relayed by the openg7250 session; draft by this
  session the same day.
- Date: 2026-12-22
- Builds on: 0116 (P-RF-3's two modes; in mode 0 `t_rf_off` is the measured decay bound), 0129
  (a) (the emulator keying build and its simulated values from tb's table), 0134 and 0142 (the
  other emulator test builds and the combined build); Annex P "Emulator test builds", "Emulator
  keying build", Table P-1 P-RF-3 and its encoding; A1.9, A3.9a items 1, 1a, 3; T-A1-36, T-A1-37,
  T-A1-41, T-A1-49.
- Question for ON8ST: should the firmware's behaviour in P-RF-3's threshold mode (mode 0, RF gone
  only below `P_rf_off`) be shown on the emulator before the radio, and if so by a build of its
  own ((a)) or in place of today's guard-time value ((b))?

Applied (2026-12-22, at acceptance of (a)): Annex P "Emulator test builds" (four builds) and the
new paragraph "Emulator threshold-mode keying build" with tb's reference-model values (mode 0,
`P_rf_off` 1000 mW, `t_rf_off` 30 ms, `00 000003E8 00007530`); `analysis/m4-evidence.md` section
7 names them and their source in tb/v1.1; T-A1-36, -37, -41, -49 name the build.

## Context

P-RF-3 has two modes (Table P-1 and its encoding, 0116): mode 0, RF counts as gone only once
forward power is below `P_rf_off`, with `t_rf_off` the measured bound on that decay; mode 1, RF
counts as gone `t_rf_off` after RF off. Which mode the radio uses is pending hardware (HIS-07,
HIS-12).

No build holds mode 0 (fw-m4): the emulator keying build (`emu-keys`, 0129 (a)) holds tb's
simulated P-RF-3 in mode 1, a guard time of 30 ms, and so does the combined keying and DDC0 build;
release and measurement builds hold no P-RF-3 until a set is stored. So the firmware's
mode-0 paths, waiting for a reading below `P_rf_off`, and what follows when it never comes
(A1.9's wait of `t_reset_wait`, the commanded reset refused with 59, "RF while not keyed" and
`RF_NOT_KEYED`, A3.9a item 1a), run today only in fw's host tests and on the reference model.

tb's rows that judge them: T-A1-36 (`RESTART` while keyed with forward power held above
`P_rf_off`: no reset, 59 after `t_reset_wait`, `RF_NOT_KEYED`), T-A1-37 (the update state's
10 min restart with forward power held), T-A1-41 (`FACTORY_RESET` while keyed with forward power
held: 59, Table A1-4 unchanged), T-A1-49 (forward power decaying slowly after the unkey: one reset
at a time during the wait). Each names the reference model; tb reports they can be judged against
the firmware only on a build that holds mode 0. On a mode-1 build RF counts as gone after 30 ms
whatever forward power does, so these rows' conditions cannot arise there.

Rows that rest on mode 1 on the emulator today: T-A3-76 (A3.9a over a band change: SEND
released, `t_rf_off`, the relays), T-A3-80 (A3.9a item 1c: in guard mode SEND released `t_rf_off`
after the bias reached 0), T-A3-81 (SEND between `t_rf_off` and `t_rf_off` + 10 ms after RF off,
"the build's simulated P-RF-3 uses the guard time").

On the emulator a mode-0 run also needs forward power to behave: held above `P_rf_off` after the
unkey, or decaying slowly through it. The emulator's sensor input fixture (used for T-A3-81's
reverse-power cases) would have to drive the forward-power reading after RF off.

## Options

### (a) A second simulated P-RF-3, mode 0, in a build kind of its own

- A fourth emulator test build: the keying build with tb's simulated P-RF-3 in mode 0 instead of
  mode 1, with a named `P_rf_off` and `t_rf_off` (the decay bound) from tb's table of simulated
  values of the reference model, every other value as `emu-keys`. Annex P "Emulator test builds"
  gains it under the same rules (never a product, the guard, its own folder and sums file, its
  start log naming it).
- Rows: T-A1-36, -37, -41, -49 run against the firmware on it (reference model and this build);
  T-A3-76, -80, -81 keep mode 1 on `emu-keys`.
- Cost: fw a feature and its image (one more image kind to build, sum, check and keep out of
  `out/`; the product image check refuses it); emu the forward-power fixture after RF off; tb the
  four rows on the new image and its table's mode-0 values; spec Annex P (a paragraph), the four
  rows, `analysis/m4-evidence.md` section 7; a gate review of the build. Each further value set
  that needs its own image would add one more kind the same way.

### (b) Mode 0 in place of mode 1 in `emu-keys`

- `emu-keys` (and the combined build) hold tb's simulated P-RF-3 in mode 0. No new image kind.
- Rows: T-A1-36, -37, -41, -49 run on it. T-A3-76, -80 and -81 lose their guard-mode cases on the
  emulator: T-A3-81's SEND bound and T-A3-80's "SEND `t_rf_off` after the bias" are written for
  the guard time and would be judged in threshold mode instead (SEND within 10 ms of the first
  reading below `P_rf_off`, B10.5), which needs the forward-power fixture in every keyed run, and
  mode 1 would then run only in host tests and on the reference model.
- Cost: fw a value change; emu the fixture for every keyed run; tb its table and the keyed rows'
  judging; spec Annex P one sentence, T-A3-80 and T-A3-81 reworded; earlier emulator evidence
  for those rows was taken in mode 1 and is not comparable.

### (c) No emulator build in mode 0; the four rows stay with the reference model and the radio

- No change. The four rows stay reference-model rows; against the firmware, mode 0 is shown by
  fw's host tests and on the radio once P-RF-3 is measured, and only if the radio uses mode 0.
- Cost: none now. Against: the commanded-reset and update paths with RF held present (A1.9) are
  safety paths that would reach the radio without a run of the firmware image.

## Recommendation

(a). It shows the four A1.9 rows against the firmware image without taking mode 1's emulator
evidence away from T-A3-76, -80 and -81, and the cost of one more image kind is known from the
three that exist. (b) trades one coverage for another and makes every keyed run need the
forward-power fixture; (c) leaves safety paths unshown before the radio. If ON8ST takes (a), the
mode-0 values are tb's (named in `analysis/m4-evidence.md` section 7 at application) and stay the
build's only, as Annex P requires of every simulated value.

## Cost

As under each option. Spec, for (a): Annex P "Emulator test builds" (the fourth build), T-A1-36,
-37, -41, -49 (the build named beside the reference model), `analysis/m4-evidence.md` section 7.

## Consequences

- Accepted (a), applied as above.
- With (a): fw builds the image kind, emu the forward-power fixture after RF off, tb the rows on
  it; the gate reviews the build as it did the other emulator builds.
- With (b): the keyed rows' judging changes, as above.
- With (c): the four rows stay as they are.

## Sources

- fw-m4 (no build holds mode 0; `emu-keys` holds the simulated mode 1, 30 ms) and tb (T-A1-36,
  -37, -41, -49 need a mode-0 build), relayed by the openg7250 session (2026-12-22).
- Spec Annex P "Emulator test builds", "Emulator keying build", Table P-1 P-RF-3 and its
  encoding; A1.9; A3.9a items 1, 1a, 1c, 3; B10.5; T-A1-36, T-A1-37, T-A1-41, T-A1-49, T-A3-76,
  T-A3-80, T-A3-81; decisions 0116, 0129, 0134, 0142; `analysis/m4-evidence.md` section 7.
