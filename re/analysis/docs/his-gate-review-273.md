# HIS gate review 273: tb/v1.1 c0c723ac..e8326ab9 and spec/draft 06317e0b..f3abf58a

Requested by openg7250 on 2026-12-23. One tb commit (e8326ab9) and two spec commits (30e234d7,
f3abf58a), pushed.

## Range checks
- c0c723ac (the cleared tb head, review 267) is an ancestor of e8326ab9, and 06317e0b (the
  cleared spec head, review 270) of f3abf58a. Neither range has a merge. origin/tb/v1.1 is
  e8326ab9 and origin/spec/draft is f3abf58a. Author and committer are on8st.
- tb's product/spec is unchanged and still equal to a2001de1. The spec range is analysis/ only.
- tb: t_flash.py and its unit file, 74 lines in and 10 out. spec: the checklist and the release
  notes, 18 lines in and 11 out.
- Saved for the record: .work/clean-room/r273/tb.diff, spec.diff and msgs.txt.

## The change
- **tb e8326ab9, T-B5-22:** it reads emu's per-word entries (op program_word, emu ed82657c).
  - With the gate open and per-word entries present, each erase and each program_word is
    judged: held at start and end, no breaks, no cycles. The run entries are not judged at
    all, so no word is judged twice and the gaps between words are not judged (spec
    29b8cae3).
  - Without per-word entries it works as before, with multi-word runs as parts.
  - With the gate closed, erases and run entries are judged: no drive over the words or the
    gaps. program_word entries are not judged, again so that no word counts twice.
  - A failing word is named.
- **spec 30e234d7:** review 270's N1, met. "Before dedd9601 ... (the unused EXTI vectors until
  6d5b7890, the DMA vectors until dedd9601) ... seen in every keyed emulator run on 78191b7b to
  6d5b7890".
- **spec f3abf58a:** the as-of lines in the checklist and the release notes move to fw dedd9601
  and tb c0c723ac, and the leak scan was rerun on them, with no new file.

## The four checks
- **Traceability:** no hardware statement.
- **Tags:** none claimed.
- **Indirect leaks:** none.
- **Safety under 0023 and 0025:** test judging and docs only. A missing field is still a part,
  never a pass.

## Scans
- **Token scan of the added lines:** EXTI and DMA in the release notes, both cleared names.
  Nothing in tb.
- **Commit-message scan:** EXTI and DMA.

## Notes (not findings)
- **N1:** program_word comes from emu ed82657c, which is not on origin/emu/bench (cleared head
  1b206b80) and not reviewed. As with review 250's N1, it comes as an emu/bench review before a
  T-B5-22 result read from it counts.
- **N2 (for tb):** per-word judging switches on when any program_word entry is present, and the
  run entries are then not judged at all. If an emulator ever wrote word entries for some runs
  and not others, the runs without words would go unjudged.
  - A check that every run entry with the gate open has its words (the same span, len/32
    words), or a part if not, would close that.
  - It does not bind with ed82657c as described (an entry per word program), so it is not a
    finding.

## Verdict
CLEARED, no findings. Review 270's N1 is closed. The cleared tb head is now e8326ab9 and the
cleared spec head is f3abf58a.

## Extension: spec/draft f3abf58a..a55c20ec

openg7250 extended the review to a55c20ec after 73e3598c was committed. It is one commit,
pushed, with no merges. Three files changed under analysis/: r1.0-status.md, the checklist and
the release notes, 12 lines in and 6 out. Saved as .work/clean-room/r273/spec-ext.diff and
msgs-ext.txt.

- **r1.0-status.md** is marked superseded (2026-12-23). It states the position of 2026-12-10
  and points to the PR checklist and the operator dashboard.
- **Checklist sections 3 and 4:**
  - no counted run since f7a89436 (2026-12-21), and the next, on fw dedd9601, is pending with
    no result claimed;
  - T-A3-81 on the keying build is not yet in a counted run;
  - the 48 keyed run waits on costs only, as 0149 (a1) keeps 64 MHz.
- **Scans:** MHz only, the core clock.
- **N3 (not a finding):** the checklist names the next counted run's emulator as "1b206b80 and
  emu's pending commits". A counted result may rest only on a reviewed emulator head. Until emu's
  pending commits (ed82657c and any after it) are cleared as an emu/bench review, the run
  counts on 1b206b80 alone, and T-B5-22's per-word judging (N1) waits for them.

**Verdict for 06317e0b..a55c20ec:** CLEARED, no findings. The cleared spec head is now a55c20ec.
