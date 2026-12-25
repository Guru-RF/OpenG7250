# 0151 — Licence: MIT for everything in OpenG7250

- Status: accepted (ON8ST, 2026-12-24, relayed by the openg7250 session); PLAN 41 settled.
  Supersedes 0018 for this repository (documents and firmware), the licence sentence of 0019, 0026
  point 5, 0027 item 4 and the licence line of 0033. Recorded by this session the same day.
- Date: 2026-12-24
- Builds on: 0018 (the licences until now, and its note that aligning with RF.Guru's usual MIT is
  a revision of 0018), 0019, 0026, 0027, 0033; `analysis/licence-statements.md` (2026-12-05) and
  `analysis/licence-owner-decision.md` (2026-12-06), the seven points put to the repository owner.
- Question for ON8ST: under which licence is the content of the OpenG7250 repository published?

Applied (2026-12-24, at acceptance): `LICENSES.md` at the root rewritten for one licence, with the
MIT text in `LICENSE` at the root (notice "Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and
ON8ST", corrected the same day on ON8ST's word); `product/spec/LICENSE.md` states MIT; the licence line of each
spec document header, `design-note.md`, `register-map.yaml` (and `tools/regmap.py`, which writes
it) and the AetherSDR RFC draft; the spec README's "Licence" section; a dated note in 0008, 0018,
0019, 0024, 0026, 0027 and 0033; `product-handover.md`'s 0018 row; the two licence analyses
closed; `analysis/r1.0-pr-checklist.md` section 1, `analysis/r1.0-readiness.md` condition 18 and
the release notes section 6. The other components' files change in their own branches, each by
its owner session (the list sent to openg7250 on 2026-12-24).

Applied (2026-12-25, gate review 286 F1, ON8ST's word): the joint holders in `LICENSES.md`'s
table, except the two `re/analysis/` rows, and in the notices of the spec's own files
(`product/spec/LICENSE.md`, the spec document headers, `design-note.md`, `register-map.yaml` and
`tools/regmap.py`, the AetherSDR RFC draft); a dated note in 0026 point 5; 0024 R7's dated note
on `re/analysis/firmware/`. The other components' notices change in their own branches.

## Context

- 0018 set CC BY 4.0 for the documents and GPL-3.0-or-later for the firmware; 0019, 0026 and 0027
  brought the reference model, g7250ctl and the test bench under GPL-3.0-or-later. `LICENSES.md`
  left the firmware, model and bench "not yet set" and the repository as a whole to the owner, and
  no branch held the GPL-3.0 text (`analysis/licence-statements.md` section 2).
- 0018 notes that RF.Guru's own firmware and apps mostly use MIT, and that aligning the firmware
  with MIT is a revision of 0018.
- `re/emu/` was already MIT (`LICENSES.md`).

## Options

The owner was asked seven points (`analysis/licence-owner-decision.md`). Point 7 (c) there, "MIT
for all code", is the nearest; this decision goes further and covers the documents too.

- (a) As decided: documents CC BY 4.0, code GPL-3.0-or-later; add the GPL-3.0 text.
- (b) MIT for everything in the repository: documents, firmware, g7250ctl, reference model, test
  bench, HIS, tools and root documents.

## Recommendation

None from this session: a choice for the repository owner, made by ON8ST on 2026-12-24 ((b)).

## Decision

- Everything in OpenG7250, except the third-party material below, is licensed under the **MIT
  licence**, one text, `LICENSE` at the root.
- Copyright: the repository's notice in `LICENSE` is "Copyright (c) 2026 Joeri Van Dooren
  (Guru-RF) and ON8ST" (ON8ST, 2026-12-24). Joeri Van Dooren (Guru-RF) and ON8ST hold
  everything together, and each part's own notice reads "Copyright (c) 2026 Joeri Van Dooren
  (Guru-RF) and ON8ST": the firmware, the test bench, g7250ctl, the emulator, the website and
  the documents (ON8ST, 2026-12-25, gate review 286 F1; this replaces 0018's "all copyright is
  held by ON8ST"). `LICENSES.md` lists the parts. Two exceptions: the third-party material
  below, and `re/analysis/`, held per part (ON8ST, 2026-12-24, gate review 284 F2): Joeri
  Van Dooren (Guru-RF) for the RE material moved in on 2026-11-19, who agrees to MIT, and ON8ST
  for the documents written there since (the gate reviews and the other analysis documents).
- Third-party code and material keep their own licence, are not covered by MIT, and stay listed
  in `LICENSES.md`: Xiegu's own files in `re/analysis/firmware/` (the stock firmware release
  and images, Xiegu's documents, driver and rig file; gate review 284 F1), under Xiegu's terms,
  for which this project grants no right (0024 R7); they are only excluded and stay where they
  are, the owner's choice (ON8ST, 2026-12-24), made knowingly against 0024 R7 for that folder
  (ON8ST, 2026-12-25; dated note in 0024); the vendored
  `embassy-stm32` 0.6.0 (`MIT OR Apache-2.0`, with its `LICENSE-MIT` and `LICENSE-APACHE`), the
  crates of the firmware's and g7250ctl's `DEPENDENCIES.md`, and the quoted protocol, TCI,
  datasheet and manual material named in `sources.md`.

## Cost

- One commit per owner session to change its licence fields, headers, READMEs and dependency
  tests; g7250ctl's packaging takes the MIT text in place of the GPL-3.0 text.
- No code or behaviour changes.

## Consequences

- `LICENSES.md` names one licence and the MIT text is in the repository; r1.0's licence item
  (`analysis/r1.0-pr-checklist.md` section 1) is done once the owner sessions' changes are on the
  branches r1.0 takes.
- GPL-3.0's installation information no longer applies. 0008's requirement that the owner can
  install their own build, and downgrade (U-8), stays as the project's own choice (0008, 0024),
  not as a licence duty.
- A modified firmware may now be shipped without its source; 0018 F2 and F3 named this against
  the permissive licences.
- Documents: MIT, like the code. The attribution 0018 D1 asked for stays as MIT's own condition:
  the copyright and permission notice go with every copy or substantial portion.
- The AetherSDR G7250 backend is code inside AetherSDR, not in this repository: it stays GPL-3.0 as
  AetherSDR (0018 A1, annex AetherSDR section 1). Only that backend is GPL-3.0.
- Dependency rules: every third-party licence the firmware and g7250ctl link offers MIT or
  Apache-2.0 (their `DEPENDENCIES.md`), both usable by MIT code; the "compatible with
  GPL-3.0-or-later" reasoning in those files and tests becomes "usable by MIT code".
- Binary packages (g7250ctl, firmware images) carry the MIT text and the licence files of the
  linked crates, as g7250ctl's `package.sh` already collects them.

## Sources

- ON8ST's decision of 2026-12-24, relayed by the openg7250 session.
- Decisions 0008, 0018, 0019, 0024, 0026, 0027, 0033.
- `analysis/licence-statements.md`, `analysis/licence-owner-decision.md`; `LICENSES.md`.
- The MIT licence text as the Open Source Initiative publishes it (opensource.org/license/mit).
