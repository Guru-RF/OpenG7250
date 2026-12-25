# HIS gate review 288: spec/draft b8e73ab9..86d2685a

Requested by openg7250 on 2026-12-25 as review 286's follow-up for F1. One commit, pushed, at
the repository root and in the spec. ON8ST's word (2026-12-25): Joeri Van Dooren (Guru-RF) and
ON8ST hold everything together. The commit also adds the dated note on 0024 R7.

## Range checks
- b8e73ab9 (the cleared spec head, review 285) is an ancestor of 86d2685a. The range has one
  commit and no merges. origin/spec/draft is 86d2685a. Author and committer are on8st.
- 14 files changed, 48 lines in and 24 out.
- Saved for the record: .work/clean-room/r288/diff.txt and msgs.txt.

## What changes
- **LICENSES.md.** The intro now says that both hold every part together and that each part's
  notice reads the same. It names two exceptions: `re/analysis/` (per part) and the third-party
  list.
  - Seven table rows now name the joint holders.
  - The two `re/analysis/` rows are unchanged, which matches review 284 extended and
    re/analysis/LICENSE (e5d06780).
  - Xiegu's entry adds "made knowingly against 0024 R7 for that folder (ON8ST, 2026-12-25)".
- **0151's Decision.** The joint holders replace "ON8ST for what ON8ST holds" and 0018's "all
  copyright is held by ON8ST", and the parts are named. The `re/analysis/` split and the
  third-party list are kept. An "Applied (2026-12-25)" paragraph lists what this commit changed.
- **0024 R7.** A dated note says that R7 does not hold for `re/analysis/firmware/`. The Xiegu
  files stay as the owner's choice, made knowingly. Releases, the reference model and the tests
  still contain no vendor image.
  - This records the state that review 284 extended's N3 found: the public repository with
    the folder on its main branch. It no longer contradicts it.
- **0026 point 5.** A dated note for the joint holders.
- **The spec's own notices** now carry the joint line: `product/spec/LICENSE.md`, the document
  headers, `design-note.md`, the RFC draft, `register-map.yaml`, and `regmap.py`'s generator
  line, which is changed together with it, so the generated file still matches.
- The sole "© ON8ST" lines left in `product/spec/` are only in the closed licence analyses,
  which record the earlier state.

## Against review 286 F1
F1 is closed. 0151 and LICENSES.md now give `product/firmware/` to Joeri Van Dooren (Guru-RF)
and ON8ST, and fw 95e781b2's notice, "Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST",
matches. 95e781b2 stands as it is.

## Clean room
- Only licence and copyright text changes. No HIS fact, requirement or test changes.
- "Stock" appears only in Xiegu's entry and in the 0024 note, to name Xiegu's release. That is
  a licensing fact, not stock behaviour.
- **Token scan:** the 0024 note, the 0151 Applied paragraph (it names `register-map.yaml`) and
  the `regmap.py` notice line. None is a hardware fact.
- **Commit-message scan:** no hits.
- **Safety under 0023 and 0025:** unchanged.

## Findings
None.

## Notes
- N1 (nit): the Notice column of the two `re/analysis/` rows says `LICENSE`. Since e5d06780
  that part has its own `re/analysis/LICENSE`, and the column could point to it, as `re/emu/`'s
  row does. This is for spec, at its next licence edit.

## Verdict
CLEARED, no findings. Review 286 F1 is closed. The cleared spec head is 86d2685a, and with
review 287 the cleared m4 head is 6185106c.
