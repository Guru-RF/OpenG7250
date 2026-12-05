# Acceptance plan for 0084–0112

> **Update 2026-12-05:** ON8ST accepted every proposed decision 0084–0115 as the answer sheet
> recommends (spec/draft bc0335a; (a) throughout, except 0094 (b), 0113 (c), 0114 (b), 0115 (a)),
> and the 14 emulator tests are numbered (T-A3-E01..E09 → T-A3-69..77, T-B10-E01..E05 →
> T-B10-49..53). Where this file calls those decisions or tests "proposed", they are now accepted
> and in force; the proposed Annex P encodings are in Table P-1.

- Status: analysis, 2026-12-01. Changes nothing normative and no decision's status. It says how
  the acceptance of 0084–0112 is applied once ON8ST answers, so that it is one review and one
  push.
- The dry run: local branch `accept/all` 4b6ba6b on spec/draft c6ddd26, built with `--etests`. It
  holds 30 commits, one per decision and one for the 14 emulator tests (section 6), each with the note "DRY RUN, not accepted" and the date 2026-12-01. Every commit
  gives 0 lint findings and trace OK, the last decision gives 572 test ids, and the emulator tests
  bring them to 586. The branch is never
  pushed as it stands: on ON8ST's answer it is built again with the real note and date.
- Tools (in `.work/scripts`, which is not committed):
  - `build_accept.py`, the builder;
  - `apply0084.py` to `apply0112.py`, one per decision. `apply0109.py` is new: design note §6 M4
    row, and 0109 named in `tools/trace.py` as not in the spec (its consequences change no spec
    text);
  - `apply_lib.py`.
- Inputs: `analysis/decision-sheet-0084-0112.md` (questions and recommended choices).

## 1. What ON8ST answers, and what follows

| ON8ST's answer | What happens |
|----------------|--------------|
| Every decision at its recommended choice ((a), and (b) for 0094) | the builder runs once with the real note and date; openg7250 reviews `accept/all` and pushes it, fast-forward |
| Some accepted, others not yet | the builder runs with `--only` and the accepted numbers (rules in section 4) |
| A decision answered with another choice, or changed | its apply script is rewritten first (each script implements the recommended choice only), shown in a dry run, then built |
| The two choices this session made (0086: a reduction holds over a change of source; 0095: the highest-power set outside every `tx_band` entry) changed | the decision file and its apply script change first, as an amendment before acceptance |

## 2. The order, and what each commit holds

Number order, 0084 to 0112. That order is safe, and the dry run shows it:
- 0102 finds the text of 0095 point 6 and rewrites it (its script takes either text);
- 0109 finds the M4 row as 0093 left it;
- 0112 needs 0105's paragraph "Measurement build";
- 0094 comes before 0095, whose P-PWR-2 encoding is a board value under 0094 (b);
- the proposed Annex P encodings (Tables P-2 to P-4) move into Table P-1 with 0095 and 0106.

Each commit is made by the builder, in this order:
1. The apply script:
   - the spec and test text;
   - the decision file's status line, "accepted (*note*); proposed *date*";
   - the handover row "accepted (*date*)";
   - two CHANGELOG entries: the acceptance line and the summary.
2. The hand edits that `apply_lib.reminder()` names, done by the builder:
   - the spec header status line: "after 1.0 also 0067–*n*", and "… 0083 on 2026-11-27, 0084–*n* on
     *date*)";
   - design-note.md "Decisions.": "0001–*n* are accepted", the date range, and the decision's
     short title added to the list;
   - the handover summary line: "0084–*n* are accepted (*date*); … are proposed, not accepted".
3. With the last decision, `spec/CHANGELOG.md` loses the paragraph "Not changes in force: the
   proposed decisions 0084–0112 …", and the "After 1.0" heading takes the date.
4. `tools/regmap.py`, `tools/trace.py`, then `tools/spec_lint.py`, which must give 0 findings or
   the build stops, then `tools/trace.py --check`.
5. One commit: "*n* accepted by ON8ST on *date* (proposal (x)): *title*", with the note and the
   lint line.

Checked on the dry run:
- the header reads "after 1.0 also 0067–0112 … 0084–0112 on 2026-12-01";
- the design note reads "0001–0112 are accepted";
- the handover line reads "0084–0112 are accepted";
- no decision file is still "proposed";
- no "proposed, not in force" text is left in the spec.

Left as it is: the spec's Sources list still reads "0020 (proposed)" and "0022 (proposed)". Both
decisions were accepted long ago, so this is an older stale mark that the acceptance does not
touch (an editorial fix of its own if wanted).

## 3. The tests tb switches from proposed to normal

Per decision, the test ids that the commit adds or rewrites. They are the same ids as in
`applied/all`, because both apply in number order. tb's `--proposed NNNN` switch for each decision
becomes the normal behaviour of the model and the bench, and its body moves from tb/proposed to
tb/v1.1.

| No. | New | Rewritten |
|-----|-----|-----------|
| 0084 | T-A3-63 | T-A1-28, T-A1-87, T-A3-16, T-B8-16, T-B10-12 |
| 0085 | T-A3-64 | — |
| 0086 | T-B10-48 | — |
| 0088 | — | T-A3-21, T-A3-61, T-B10-13 |
| 0089 | T-A3-65 | — |
| 0090 | T-A3-66 | — |
| 0091 | — | T-B8-14 |
| 0094 | — | T-A1-64, T-A1-87, T-A1-96, T-A3-03 |
| 0095 | T-A1-102 | — |
| 0098 | T-A1-103 | — |
| 0099 | T-B8-22 | — |
| 0100 | T-B8-23 | — |
| 0101 | T-B8-24 | — |
| 0102 | T-B9-07 | — |
| 0103 | T-A3-67 | — |
| 0104 | — | T-A1-86, T-A1-92 |
| 0105 | T-A1-104 | — |
| 0106 | T-A1-105 | — |
| 0107 | T-A3-68 | T-B8-13 |
| 0108 | T-B5-24 | — |
| 0110 | — | T-B5-12 |
| 0111 | — | T-A1-12, T-B11-12 |
| 0112 | T-A1-106 | — |

In all: 17 new tests (555 to 572) and 18 rewritten (T-A1-87 by both 0084 and 0094).

- No test change: 0087, 0092, 0093, 0096, 0097 and 0109. Their effect is checked through other
  tests, or they are process decisions.
- With 0092 and 0109 accepted, M3 and M4 close only by ON8ST's later decision on the evidence
  files. Accepting them does not close the milestones.
- tb's model switches for the amended decisions follow their amended text: 0086 point 4, 0095
  point 6 per band, 0098 one PA temperature entry, 0104 item 4. tb has them on tb/proposed.

## 4. A partial acceptance

- `--only` takes the accepted numbers, and the builder keeps number order among them.
- **Test ids shift.** `add_test` gives the next free number in a test table. So with a partial
  acceptance, a new test can get another id than the tables of section 3 show (for example,
  without 0085, 0089's test would be T-A3-64). tb takes the ids from the built branch, not from
  this file.
- **Dependencies:**
  - 0112 needs 0105 (its script stops with "apply 0105 first");
  - 0102 works with or without 0095;
  - 0109 with or without 0093;
  - 0094 (b) without 0095 leaves Table P-3 a proposed board encoding;
  - 0106 without 0094 still marks its kinds as 0094 proposes. Check that against ON8ST's answer
    on 0094 before building.
- The status lines stay correct for any set. The header and design note name the accepted numbers
  as a range where they run without a gap, and as a list where they do not. The handover line
  names the rest as proposed.

## 5. The steps on ON8ST's answer

1. openg7250 relays the answer, with the words and the date.
2. If any decision is answered otherwise than recommended, its script is changed first (section
   1), and the dry run is repeated.
3. `python3 .work/scripts/build_accept.py --note 'ON8ST, <date>, "<words>", relayed by the
   openg7250 session' --date <date> [--only …] --worktree <scratch folder>`.
4. The branch `accept/all`, one commit per decision on top of spec/draft, goes to openg7250 for
   one review (leak scan, lint) and one push of spec/draft to it, fast-forward.
5. After the push:
   - tb switches the tests of section 3;
   - `applied/all` falls away (nothing is left proposed), or is rebuilt for whatever stays
     proposed;
   - the spec 1.1 tag is ON8ST's, from `analysis/spec-1.1-changelog-draft.md`.

## 6. The 14 proposed emulator tests

The rows T-A3-E01 to -E09 and T-B10-E01 to -E05 sit in Annex X3 in two blocks marked "Proposed, not
in force" (d5e64c7). Lint does not count ids of that form (it needs digits last). At their
acceptance they take numbered ids, so that lint counts them.

- **Script:** `.work/scripts/apply_etests.py`, the last step of the builder with `--etests`. It
  moves each row to the end of its test table under the next free number, adding "(was T-…-E…,
  proposed; coverage audit)"; it removes both proposed blocks and CHANGELOG's "Also not in force"
  paragraph, and adds an acceptance line to the CHANGELOG. It prints the mapping, and the commit
  message carries it.
- **The mapping** when all of 0084–0112 are accepted first (the highest numbers are then T-A3-68 and
  T-B10-48):

| Proposed | Numbered |
|----------|----------|
| T-A3-E01 to T-A3-E09 | T-A3-69 to T-A3-77 |
| T-B10-E01 to T-B10-E05 | T-B10-49 to T-B10-53 |

- With a partial acceptance the numbers start lower: after the highest T-A3 and T-B10 ids then in
  the spec. tb renames its tests from the printed mapping of the build that is pushed, not from
  this table.
- These tests are ON8ST's to accept with the round or later. Without `--etests` they stay
  proposed, and the builder leaves their blocks and the CHANGELOG paragraph as they are.
