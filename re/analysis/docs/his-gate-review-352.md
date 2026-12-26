# HIS gate review 352: spec/draft 89400955..1c33ae4c

Verdict: **CLEARED**, no findings. 346 N1, N2 and N3 are closed.
Cleared spec/draft head: 1c33ae4c.

## Range
- 89400955 is an ancestor of origin/spec/draft 1c33ae4c. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed:
  - analysis/measurement-protocols.md (0.2a, 0.3);
  - analysis/operator-instruction-p-sen-3-leakage.md;
  - analysis/radio-day-checklist.md;
  - decisions/0105 (item 6's third note);
  - spec/CHANGELOG.md.
- Saved in .work/clean-room/r352/.
- openg7250 reports ff ok, lint 0 of 609, trace 0, regmap clean and scan clean.

## Scans
- Diff token scan and message scan: only the DG-503's MHz figures, which are bench equipment.
- stock, V1.0.1, V2.0.1, factory: 0. "factory" was removed from 0.2a.
- Removed asserts: none.

## Content
- **346 N1. Closed.**
  - The ±5 % is now "flat" per [DG503-SM] 1.2.
  - The 14 to 50 MHz near-high-power figure is labelled the spec's conservative reading of the calibration points and the 28.5 MHz, 100 W alignment (2.4, 2.6). That matches the manual as I read it in 346.
  - 0.2a now says "calibration points".
- **346 N2. Closed.** "Larger and not stated below 14 MHz and at low power" now appears in all four places: 0.2a, 0.3, the checklist and 0105. That covers 7 and 10 MHz.
- **346 N3. Closed.** For leakage set-up (a), the DG-503 is used in one of three ways:
  - switched off for the readings; or
  - each band is read with it on and off, both logged, and the off reading counts; or
  - it is taken out.

  The off reading excludes the meter's own noise, so P-SEN-3's threshold comes from the radio's leakage alone, which fails closed. The meter's coupler is passive, so it passes RF the same whether on or off.
- **Safety.** No power figure, cap or stop rule changes. The bare-port preconditions and the −5 dBm limit are untouched.
- **Clean-room.** Bench equipment only. No stock behaviour, no radio hardware fact.
