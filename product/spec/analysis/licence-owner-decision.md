# Licence: seven points for the owner to decide (PLAN 41)

- Answered 2026-12-24: ON8ST decided MIT for everything in OpenG7250, documents included
  (decision 0151), beyond point 7 (c). So point 1 is (b) with MIT, point 2 is one MIT text at the
  root (`LICENSE`), point 3's GPL condition falls away, point 4 stands (the firmware has
  `DEPENDENCIES.md` since), points 5 and 6 follow from the owner sessions' changes. Kept as
  history.
- Status: analysis, 2026-12-06. A sheet for the repository owner (Guru-RF), through ON8ST, to
  answer point by point. It changes no licence, header or file. Each answer becomes its own
  change afterwards, made by the session that owns the files concerned.
- Basis: `analysis/licence-statements.md` (2026-12-05; branches `spec/draft` 142a943, `fw/v2`,
  `ctl/main`, `tb/main` as fetched that day), decisions 0018, 0019 and 0026, and `LICENSES.md` at
  the root. The file counts and contents are as that analysis found them. They are to be checked
  again on the branches before any change is made.
- What r1.0 needs, at least (`analysis/r1.0-pr-checklist.md` section 1): an answer to points 1
  and 2, so that `LICENSES.md` names a licence for the firmware and the licence text is in the
  repository. g7250ctl cannot package without that text (`package.sh`;
  `analysis/r1.0-readiness.md` condition 18).

## How to answer

For each point, pick one option (or write another). An option marked "(as decided)" keeps what
the accepted decisions already say. Any other option revises a decision, named in the option.
Points 2, 4 and 6 depend on point 1: if point 1 is not GPL, they change as noted.

| Point | Subject | Answer |
|-------|---------|--------|
| 1 | Firmware, model and bench in `LICENSES.md` | |
| 2 | Where the licence text goes | |
| 3 | 0018's SDK check | |
| 4 | Firmware dependency list | |
| 5 | The test bench's citation | |
| 6 | SPDX headers in the model and the bench | |
| 7 | The repository as a whole | |

## 1. Firmware, reference model and test bench in `LICENSES.md`

Now: `LICENSES.md` says "not yet set" for `product/firmware/`, `product/refmodel/` and
`testbench/`. Decision 0018 (firmware) and 0019 (model and tests) set GPL-3.0-or-later, © ON8ST.
Every README, `Cargo.toml` and SPDX header of the three says so too.

- **(a) GPL-3.0-or-later, as decided.**
  - Changes: three rows of `LICENSES.md`; nothing else.
  - No decision changes.
- **(b) Another licence, for example MIT or Apache-2.0.**
  - Revises 0018 and 0019 by a new decision.
  - Changes the three READMEs' "Licence" sections, the `license` field of each `Cargo.toml`
    (the firmware workspace and the model), the SPDX headers of the firmware sources (129 files
    on 2026-12-05), and `LICENSES.md`.
  - g7250ctl (GPL-3.0-or-later, 0026) would then differ from the firmware unless point 7 also
    changes it.
- **(c) Leave it unset.**
  - No change.
  - r1.0 cannot be released, because a release needs a stated licence
    (`analysis/r1.0-pr-checklist.md` section 1).

## 2. Where the licence text goes

Now: four components declare GPL-3.0-or-later, but no branch holds the GPL-3.0 text. g7250ctl's
`package.sh` expects it at `LICENSES/GPL-3.0-or-later.txt` and refuses to package without it.

- **(a) One copy at the root, `LICENSES/GPL-3.0-or-later.txt`.** This is the layout the REUSE
  specification uses, and the path `package.sh` already expects.
  - Changes: one file, the unmodified text as the Free Software Foundation publishes it.
  - `LICENSES.md` points to it.
- **(b) One copy per component** (`COPYING` in `product/firmware/`, `product/tools/g7250ctl/`,
  `product/refmodel/`, `testbench/`).
  - Changes: four files.
  - `package.sh`'s path changes (ctl).
- If point 1 is (b), the text of the licence chosen there goes in its place, in the same layout.
  The CC BY 4.0 text stays where it is (`product/spec/LICENSE.md`).

## 3. 0018's check of the vendor SDK and drivers

Now: 0018 makes GPL-3.0-or-later conditional on a check of the vendor SDK and CH394Q driver
licences, with "result recorded here". No result is recorded. The firmware vendors one
third-party crate, `embassy-stm32` 0.6.0, under `MIT OR Apache-2.0`, which can be combined with
GPL-3.0. Whether any vendor SDK or vendor driver code is used is not written down.

- **(a) Record the result in 0018, as an addendum.**
  - The addendum says: no vendor SDK is used; `embassy-stm32` is `MIT OR Apache-2.0`, compatible;
    the CH394Q driver is the project's own code.
  - First, fw confirms both facts on `fw/v2`: no vendor SDK, and its own CH394Q driver.
  - Changes: a few lines in 0018. GPL-3.0-or-later then stands without a condition.
- **(b) Leave it open.**
  - No change.
  - The firmware's licence stays conditional in the text.
- If fw finds vendor code that cannot be combined with GPL-3.0, 0018's own fallback applies:
  Apache-2.0 for the firmware, by a revision of 0018. Point 1 would then change with it.

## 4. Third-party code in the firmware listed

Now: 0018 asks that third-party code in the firmware keep its licence "and is listed". g7250ctl
has `DEPENDENCIES.md`; the firmware has no list. The vendored `embassy-stm32` keeps its licence
files, but nothing lists it or the crates in `Cargo.lock`.

- **(a) A `DEPENDENCIES.md` for the firmware, as g7250ctl has.**
  - fw writes it from `Cargo.lock` and the vendored crates, and keeps it current with each
    dependency change.
  - Changes: one file.
- **(b) A list generated at each release and shipped with the package**, not kept in the
  repository.
  - Changes: the release script (fw).
  - It meets 0018 at each release only.
- **(c) No list.**
  - No change.
  - The repository does not meet 0018's "and is listed"; 0018 would need revising.

## 5. The test bench's citation

Now: `testbench/README.md` cites 0018 alone. The tests come under 0018 through 0019. The
licence is the same; only the citation is short.

- **(a) Cite 0018 and 0019.**
  - Changes: one line in `testbench/README.md` (tb).
- **(b) Leave it.**
  - No change.

## 6. SPDX headers in the reference model and the bench

Now: the firmware and g7250ctl sources carry SPDX headers. The reference model and the bench
carry none; their `Cargo.toml` states the licence. This is not a disagreement about the licence,
only about how it is marked.

- **(a) SPDX headers in the model's and the bench's sources too**, as in the firmware.
  - Changes: one line at the top of each source file (tb).
- **(b) The `Cargo.toml` field only.**
  - `LICENSES.md` states that the model and the bench are marked that way.
  - Changes: one sentence in `LICENSES.md`.
- **(c) The whole repository marked by the REUSE specification**: every file, documents included,
  carries a header or is covered by a `REUSE.toml`.
  - Changes: many files across every branch.
  - The most uniform, and the most work.

## 7. The repository as a whole, and the root documents and scripts

Now: `LICENSES.md` leaves a licence for the repository as a whole to the owner, and proposes CC BY
4.0 for the root documents and MIT for the scripts. No decision covers them. 0018 notes that the
owner's own projects mostly use MIT, and that aligning the firmware with MIT would be a revision
of 0018.

- **(a) As `LICENSES.md` proposes.**
  - CC BY 4.0 for the root documents (`README.md`, `ROADMAP.md`, `CLEANROOM.md`,
    `CONTRIBUTING.md`, `SECURITY.md`); MIT for the scripts outside the components.
  - Each component keeps its own licence (spec CC BY 4.0, code GPL-3.0-or-later).
  - Changes: `LICENSES.md`, the MIT text at `LICENSES/MIT.txt`, and a decision that records it
    (a new decision, since none covers the root).
- **(b) The documents under CC BY 4.0 and all code, scripts included, under GPL-3.0-or-later.**
  - Changes: `LICENSES.md` and a new decision. No MIT text is needed.
- **(c) MIT for all code, the firmware, g7250ctl, the model and the bench included.**
  - Revises 0018, 0019 and 0026.
  - Changes everything listed under point 1 (b), and g7250ctl's README, `Cargo.toml` and SPDX
    headers too.
- **(d) Leave it unset.**
  - No change.
  - The root files then carry no licence: others may read them but have no grant to reuse them.

## After the answers

- This session drafts what is needed:
  - the decision or addendum each answer requires (point 3 (a); point 7 (a) or (b); any revision
    under point 1 (b) or 7 (c));
  - the `LICENSES.md` rows, for openg7250's review.
- The sessions that own the files make their changes, each its own commit:
  - fw: the firmware README, `Cargo.toml`, SPDX headers, `DEPENDENCIES.md`, and the SDK check;
  - ctl: g7250ctl and `package.sh`;
  - tb: the model and the bench;
  - the licence texts at the root: openg7250, or this session if asked.
- `analysis/r1.0-pr-checklist.md` section 1 is ticked once points 1 and 2 are done.
