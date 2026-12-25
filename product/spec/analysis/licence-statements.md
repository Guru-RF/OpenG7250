# Licence statements in product/, and where they disagree

- Closed 2026-12-24: ON8ST decided MIT for everything in OpenG7250 (decision 0151; PLAN 41
  settled). The statements below are as found on 2026-12-05 and are kept as history; what
  changes, per branch and owner session, is in 0151's Applied paragraph for spec/draft and in the
  list sent to openg7250 on 2026-12-24 for the other branches.
- Status: analysis, 2026-12-05 (PLAN 41). Changes nothing: no licence, header or file is changed
  here. A list for the repository owner's decision (Guru-RF), raised by ON8ST.
- Scope: `LICENSES.md` at the repository root (its product rows), and every licence statement
  under `product/` and `testbench/`: licence files, `Cargo.toml` licence fields, SPDX headers,
  README "Licence" sections, the spec headers, and the decisions that set licences. Rows of
  `LICENSES.md` outside the product side are left out.
- Branches read (at origin as fetched on 2026-12-05): `spec/draft` 142a943 (the documents,
  `LICENSES.md`, the READMEs), `fw/v2` (firmware), `ctl/main` (g7250ctl), `tb/main` (reference
  model). Code is on its own branch; `main` holds only the READMEs.

## 1. The statements

### 1.1 What the decisions set

| Source | Covers | Licence |
|--------|--------|---------|
| 0018 (accepted 2026-11-19) | documents in this repository | CC BY 4.0, © ON8ST |
| 0018 | firmware | GPL-3.0-or-later, © ON8ST; Apache-2.0 instead if a needed vendor SDK or driver cannot be combined with GPL code, with 0018 then revised |
| 0018 | the AetherSDR G7250 backend | GPL-3.0 (as AetherSDR), © ON8ST for the contributed code |
| 0019 | the reference model and the tests | "licensed under 0018 (code: GPL-3.0-or-later unless a vendor SDK forbids it; the model needs no vendor SDK)" |
| 0026 point 5 | g7250ctl | GPL-3.0-or-later, © ON8ST |

### 1.2 What the files say

| Where | Statement |
|-------|-----------|
| `LICENSES.md` (root), row `product/spec/` | CC BY 4.0, ON8ST, `product/spec/LICENSE.md` |
| `LICENSES.md`, row `product/tools/g7250ctl/` | GPL-3.0-or-later, ON8ST, decision 0026 |
| `LICENSES.md`, row `product/firmware/`, `product/refmodel/`, `testbench/` | "not yet set", "to be decided" |
| `LICENSES.md`, preamble | "The repository as a whole has no single licence yet; that is the repository owner's decision." |
| `product/spec/LICENSE.md` | CC BY 4.0, © 2026 ON8ST, for the documents in `product/spec/`; "Firmware and host software are licensed separately; see decision 0018" |
| Spec headers: `network-interface.md`, `part-c-tci-profile.md`, `annex-aethersdr.md`, `glossary.md`, `CHANGELOG.md`, `register-map.yaml`, `design-note.md` | © 2026 ON8ST, CC BY 4.0 |
| `product/spec/README.md` "Licence" | documents CC BY 4.0 (`LICENSE.md`; 0018) |
| `product/firmware/README.md` "Licence" | GPL-3.0-or-later, © 2026 ON8ST; Apache-2.0 only if a vendor SDK forbids GPL (0018) |
| `fw/v2` `product/firmware/Cargo.toml` | SPDX GPL-3.0-or-later; `license = "GPL-3.0-or-later"` for the workspace |
| `fw/v2` crates (`board`, `board/app`, `board/boot`, `board/common`, `crates/*`, `tools/imgtool`) | `license.workspace = true` (GPL-3.0-or-later) |
| `fw/v2` sources | SPDX GPL-3.0-or-later on 129 files |
| `fw/v2` `product/firmware/board/vendor/embassy-stm32-0.6.0/` | third-party, `MIT OR Apache-2.0`, with its `LICENSE-MIT` and `LICENSE-APACHE` |
| `product/tools/g7250ctl/README.md` "Licence" | GPL-3.0-or-later, © 2026 ON8ST (0018, 0026) |
| `ctl/main` `product/tools/g7250ctl/Cargo.toml` | SPDX GPL-3.0-or-later; `license = "GPL-3.0-or-later"` |
| `ctl/main` `product/tools/g7250ctl/DEPENDENCIES.md` | every linked crate listed with its licence; all offer MIT or Apache-2.0 |
| `ctl/main` `product/tools/g7250ctl/scripts/package.sh` | requires the GPL-3.0 text at `LICENSES/GPL-3.0-or-later.txt` and refuses to package without it |
| `product/refmodel/README.md` "Licence" | GPL-3.0-or-later, © 2026 ON8ST (0018, 0019) |
| `tb/main` `product/refmodel/Cargo.toml` | `license = "GPL-3.0-or-later"`; no SPDX headers in the model or the bench |
| `testbench/README.md` "Licence" | GPL-3.0-or-later, © 2026 ON8ST (0018) |

## 2. Where they disagree

1. **Firmware, reference model and test bench.** `LICENSES.md` says "not yet set". 0018 sets the
   firmware's licence and 0019 the model's and the tests', and every README, `Cargo.toml` and SPDX
   header of the three says GPL-3.0-or-later. `LICENSES.md` is the only statement that differs.
2. **No GPL-3.0 text in the repository.** Four components (firmware, g7250ctl, the reference
   model, the test bench) declare GPL-3.0-or-later, but none of the four branches holds the
   licence text: the only licence files under `product/` are the spec's `LICENSE.md` (CC BY 4.0)
   and the vendored crate's own two. g7250ctl's `package.sh` therefore refuses to package
   (`analysis/r1.0-readiness.md` condition 18), and a firmware release would ship without it.
3. **0018's SDK check is not recorded.** 0018 makes GPL-3.0-or-later conditional on a check of
   the vendor SDK and the CH394Q driver licences, "result recorded here". 0018 records no result.
   The firmware on `fw/v2` vendors one third-party crate, `embassy-stm32` (`MIT OR Apache-2.0`),
   which can be combined with GPL-3.0; whether that closes the check, and whether any vendor SDK
   is used, is not written down.
4. **Third-party code in the firmware is not listed.** 0018 asks that third-party code in the
   firmware keeps its licence "and is listed". g7250ctl has `DEPENDENCIES.md`; the firmware has
   no such list (the vendored `embassy-stm32` keeps its licence files, but nothing lists it or the
   crates in `Cargo.lock`).
5. **The basis cited differs.** `testbench/README.md` cites 0018 alone; 0018 covers documents,
   firmware and the AetherSDR backend, and the tests are brought under it by 0019. The licence is
   the same; only the citation is short.
6. **SPDX headers.** Firmware and g7250ctl sources carry SPDX headers; the reference model and the
   bench carry none. Not a disagreement about the licence, only about how it is marked.
7. **The whole repository.** `LICENSES.md` leaves a licence for the repository as a whole to the
   owner, and proposes CC BY 4.0 for root documents and MIT for scripts. No decision covers them.
   0018 notes that RF.Guru's own projects mostly use MIT, and that aligning the firmware with MIT
   would be a revision of 0018.

## 3. For the owner's decision

None of this is decided here. The choices the list leads to:
- Whether `LICENSES.md` takes over 0018 and 0019 for `product/firmware/`, `product/refmodel/` and
  `testbench/` (item 1), or the owner sets another licence, which would revise 0018 and 0019 and
  every statement of section 1.2.
- Where the GPL-3.0 text goes (item 2; `package.sh` expects `LICENSES/GPL-3.0-or-later.txt`).
- Whether 0018 records the SDK check's result, and the firmware gets a dependency list (items 3,
  4).
- The licence of the repository as a whole and of the root documents and scripts (item 7).
