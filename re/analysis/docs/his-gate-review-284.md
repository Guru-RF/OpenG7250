# HIS gate review 284: spec/draft 31837d48..0e205c3c

Requested by openg7250 on 2026-12-24. Two commits, pushed, product side (the spec) and the
repository root: decision 0151, MIT for everything in OpenG7250. openg7250 asked me to check
especially two things: that no third-party text is relicensed, and that the RE side's
statement names the right holder.

## Range checks
- 31837d48 (the cleared spec head, review 280) is an ancestor of 0e205c3c. The range has two
  commits and no merges. origin/spec/draft is 0e205c3c. Author and committer are on8st.
- 28 files changed, 208 lines in and 49 out:
  - a new root `LICENSE` (the MIT text, "Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and
    ON8ST");
  - `LICENSES.md` rewritten;
  - decision 0151 added;
  - dated notes in 0008, 0018, 0019, 0024, 0026, 0027 and 0033;
  - the licence lines of the spec headers, `register-map.yaml`, `regmap.py`, the design note,
    the RFC draft and the README;
  - the two licence analyses closed;
  - the checklist, readiness condition 18 and section 6 of the release notes.
- Saved for the record: .work/clean-room/r284/diff.txt and msgs.txt.

## Clean room
- No HIS fact, requirement or test changes. The diff only changes licence and copyright text.
- No stock behaviour is described. "Stock" appears only in 0024's existing sentence that the
  stock firmware is the vendor's and the project has no right to redistribute it.
- **Token scan:** CH394 (in the quoted-material list, as before), and nothing else.
- **Commit-message scan:** no hits.
- **Safety under 0023 and 0025:** unchanged. 0008's owner install and downgrade (U-8) stay as
  the project's own choice.

## Findings
- **F1: third-party material in re/analysis is not excluded.**
  - `LICENSES.md` opens with "Everything in this repository is licensed under the MIT licence".
    Its re/analysis row is "MIT, Joeri Van Dooren (Guru-RF)", with no exception.
  - Its third-party list (and 0151's Decision) names only the vendored embassy-stm32, the
    linked crates, and the material quoted in the spec.
  - But re/analysis/firmware/ tracks Xiegu's own files, moved in with 71382c2f (2026-11-19):
    - the V1.0.1 release zip;
    - the Main and Control unit firmware images (.bbf, .ctl);
    - the update guide and the CI-V reference (PDF);
    - ExtIO_G7250.dll and G7250.rig;
    - the release note and readme.1st.
  - As written, the root statement and the row read as putting Xiegu's firmware, manuals and
    DLL under MIT. 0024 already says this project has no right to redistribute the stock
    firmware, still less to license it.
  - **Fix (spec side):**
    - The opening line says "except the third-party material listed below".
    - The third-party list (and 0151) adds re/analysis/firmware/: Xiegu's material under
      Xiegu's terms, not covered by this repository's licence.
    - Outside re/analysis/firmware/, the re/analysis docs quote only facts and conclusions. The
      sharing rule in docs/fventuri-findings.md already forbids publishing firmware bytes or
      decompiler output.
- **F2: the holder of re/analysis.**
  - git: every commit under re/analysis is authored by ON8ST (on8st or ON8ST).
  - The material moved in with 71382c2f is the repository owner's earlier RE work. Joeri as
    its holder is consistent with the old `LICENSES.md` row, and with ON8ST's word that Joeri
    agrees.
  - But since then, re/analysis/docs has gained 283 gate reviews (this one included) and about
    18 other docs, written by ON8ST's sessions. 0151's own Decision says "ON8ST for what ON8ST
    holds, as before (0018: ON8ST asked that all copyright is held by ON8ST)".
  - So "re/analysis: Joeri Van Dooren (Guru-RF)" alone is right only if ON8ST means its own
    re/analysis docs to go to Joeri as well.
  - **ON8ST's call.** Either:
    - the row names both: Joeri Van Dooren (Guru-RF) for the RE material moved in on
      2026-11-19, and ON8ST for the docs written since; or
    - ON8ST states that its re/analysis docs are held by Joeri, and 0151 records that.

## Notes
- **N1 (re/analysis/LICENSE).** openg7250 asked me to add re/analysis/LICENSE with the MIT
  text and "Copyright (c) 2026 Joeri Van Dooren (Guru-RF)". I hold it until F1 and F2 are
  answered. A bare MIT text in re/analysis would cover re/analysis/firmware/ too, and its
  notice depends on F2. When it is added, the file should carry one scope line above the MIT
  text: it covers the analysis, docs and scripts in re/analysis, and not re/analysis/firmware/,
  which is Xiegu's material under Xiegu's terms.
- **N2.** The holders of his/ (ON8ST) and re/emu (ON8ST, its own LICENSE) agree with git
  authorship.

## Verdict
FINDINGS F1 and F2. Neither is a clean-room leak. Both are about what the licence statements
cover and who they name. The cleared spec head stays 31837d48 until the fix. re/analysis/LICENSE
waits on F1 and F2.

## Extension: spec/draft 0e205c3c..1fcfdb06 (2026-12-24)
- **Range checks:** 0e205c3c is an ancestor of 1fcfdb06. One commit, no merges in
  31837d48..1fcfdb06. origin/spec/draft is 1fcfdb06. Author and committer are on8st.
- **The change:** 3 files changed, 24 lines in and 7 out (LICENSES.md, 0151, the CHANGELOG).
  Saved for the record: .work/clean-room/r284/diff-ext.txt and msgs-ext.txt.
- **F1 closed.**
  - LICENSES.md's opening now excepts the third-party material listed.
  - The list now starts with re/analysis/firmware/: Xiegu's own files, under Xiegu's terms,
    with no right granted (0024 R7), excluded only and kept where they are.
  - 0151's Decision says the same.
- **F2 closed.**
  - re/analysis now has two rows, both MIT: Joeri Van Dooren (Guru-RF) for the RE material
    moved in on 2026-11-19, except re/analysis/firmware/, and ON8ST for the documents written
    since.
  - 0151 records both holders, as ON8ST said.
- **Clean room:** no HIS fact, requirement or test changes. The token scan finds nothing. The
  message names the stock firmware only as excluded material.
- **N3 (the owner's choice, for the record).** 0024 R7 says this project never redistributes
  a vendor image, "no release, repository, ...". Keeping Xiegu's files in re/analysis/firmware/
  is ON8ST's choice. They stay excluded from the licence. If the repository is ever published,
  R7 applies to that folder.
- **N4.** The root LICENSE keeps the bare MIT text with the two-holder notice. Its scope is
  what LICENSES.md says. re/analysis/LICENSE (added beside this review, in its own commit)
  carries the scope line for re/analysis.

## Verdict (extension)
CLEARED, no findings. F1 and F2 are closed. The cleared spec head is now 1fcfdb06.
