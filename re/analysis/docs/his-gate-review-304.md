# HIS gate review 304: spec/draft 3f96443e..0a73ef3f

Requested by openg7250 on 2026-12-25. One pushed commit on the product side (the spec). It
brings the r1.0 checklist to today's heads.

## Range checks
- 3f96443e, the cleared spec head, is an ancestor of 0a73ef3f. origin/spec/draft is 0a73ef3f.
- There is one commit and no merges. Author and committer are on8st.
- 1 file changed, 13 lines in and 5 out: analysis/r1.0-pr-checklist.md.
- Saved for the record: .work/clean-room/r304/diff.txt and msgs.txt.

## Clean-room scan
The diff and messages have no hits. There are no hits for "stock", "V1.0.1", "V2.0.1" or
"factory".

## Content
- **The licence item by branch.**
  - fw/v2-m1 (95e781b2) and tb/v1.1 carry MIT.
  - ctl/main eca1d1f6 does not: 116 files under product/tools still name GPL. That matches the
    gate's count in its ctl notes.
  - ctl needs the MIT firmware tree first. That matches the gate's blocker: g7250-proto by path.
- **Section 5, the TX lock audit.** The recheck is marked done: docs/tx-lock-audit.md section 12
  on dbaae19c, reached on fw/v2-m1 at 13189f40, review 303 cited by its id. The 303 N1 wording
  is marked for fw's next commit. Correct.
- **The release notes' date.** It now reads 2026-12-25, for 0152 and section 6. Correct.
- **Section 7, the leak list.** "No file more" at fw/v2-m1 13189f40, tb/v1.1 82797dde and
  ctl/main eca1d1f6. I re-checked the 64-hex rule with git grep:
  - **fw:** auth.rs, ctl_encodings.rs and rf_path_0_7.rs, beside the two Cargo.locks that are
    already allowed. That makes the same three files.
  - **tb:** only refmodel crypto.rs and catalogue.json, both already in leak-allow.txt, so
    nothing more.
  - **ctl:** five files hold 64 hex, Cargo.lock included. The text's "six ctl files" counts home
    paths too, which I did not re-check here.
  - **spec:** none, as review 300's notes found.

## Notes
- **N1 (spec, status).** "ctl's owner is open with ON8ST" is out of date. On 2026-12-25 ON8ST
  chose "Beiden overal" (both, everywhere): the joint notice "Joeri Van Dooren (Guru-RF) and
  ON8ST" in every part, ctl included, as openg7250 relayed.
  - The checklist's licence item should say so.
  - A dated note in 0151 should record the choice for ctl.

  The text was right when it was written, so this is not a finding.
- **The tb side note.** The summary of tb commit 2e9d5119 still says "chain A bit 7 one of the
  relays". It is pushed history and is not rewritten. Its imported spec text is current, so no
  action is needed. The gate agrees.

## Verdict
CLEARED, no findings. The cleared spec head becomes 0a73ef3f. N1 goes to spec.
