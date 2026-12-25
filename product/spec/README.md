# G7250 product spec

The network interface of the open firmware for the Xiegu G7250 main unit, toward r1.0. This folder
is on the product side of a clean room (`AGENTS.md`): it is written from the hardware-interface
spec (HIS), public documents and its own decisions, never from the reverse-engineering side.

## Layout

| Path | What it is |
|------|------------|
| `spec/network-interface.md` | The spec. **Part A** (A1 management channel, A2 ownership and level, A3 safety) holds what both levels share. **Part B** (B1–B11) is level 1, G7250-P2 over openHPSDR Protocol 2. Then the annexes: **M** (management payloads), **P** (pending hardware values, Table P-1, the freeze rule), **X1** (differences from standard P2), **X2** and **X3** (the conformance tests, T-…) |
| `spec/part-c-tci-profile.md` | **Part C**, level 2 (TCI), behind gate G6 |
| `spec/annex-aethersdr.md` | The AetherSDR integration annex |
| `spec/glossary.md` | Terms |
| `spec/register-map.yaml` | The register map and codes as data, **generated** from Tables B8-2, B8-3 and A1-2 by `tools/regmap.py`; never edit it by hand |
| `spec/traceability-auto.md` | Decision to spec section, **generated** by `tools/trace.py` |
| `spec/CHANGELOG.md` | Every change since 1.0: accepted decisions, editorial changes, tools, and what is not in force |
| `decisions/NNNN-*.md` | One decision per file, numbered: context, decision, alternatives, cost, consequences, sources, and a status line |
| `product-handover.md` | The index of every decision with its status |
| `design-note.md` | The overall design and the milestones (§6) |
| `open-questions-his.md` | Questions for the HIS (HIS-01 to HIS-21) |
| `sources.md` | The source keys cited as `[KEY]` |
| `analysis/` | Analysis, not normative: evidence for the milestones, the decision and answer sheets, the measurement protocols, the readiness list, the Annex P index, the release-notes draft |
| `drafts/`, `outreach/` | Drafts for other parties (the AetherSDR RFC, the board-type request) |
| `review-guide-rc4.md` | The guide of an earlier review round |
| `tools/` | `spec_lint.py`, `trace.py`, `regmap.py`, `budget.py` |

The spec's version and status are in the header of `spec/network-interface.md`: version 1.1 (tag
`spec-v1.1`, 2026-12-06), with the decisions accepted after it listed under "After 1.1" in
`spec/CHANGELOG.md`.

## The tools

Run every command from this folder (`product/spec`).

| Command | What it does | Exit |
|---------|--------------|------|
| `python3 tools/spec_lint.py` | the lint, L1 to L12 (listed in its header): open TBDs, decision and HIS references, normative text without a source, test ids defined once, register names and addresses against the YAML, Annex P ids defined and used, the generated files up to date, every test row citing a section | 1 on any finding |
| `python3 tools/trace.py` | writes `spec/traceability-auto.md` | 1 if a decision with consequences is cited nowhere |
| `python3 tools/trace.py --check` | checks that file is up to date, without writing | 1 if out of date |
| `python3 tools/regmap.py` | writes `spec/register-map.yaml` from the spec tables | |
| `python3 tools/regmap.py --check` | checks the YAML against the tables, without writing | 1 if different |
| `python3 tools/budget.py` | recomputes the CH394 network budget tables of 0004 | 1 if a check fails |

A spec-text change is ready to commit when `regmap.py` and `trace.py` have been run, both generated
files are committed with it, `git status` is clean, and `spec_lint.py` gives 0 findings on a clean
checkout of the commit (not only on the working tree).

## How a decision moves

1. **Proposed.** A new file `decisions/NNNN-<title>.md` with the status line
   `- Status: proposed (YYYY-MM-DD), not accepted.` and the question for ON8ST, then a row
   `| NNNN | … | proposed (YYYY-MM-DD) |` in `product-handover.md` and the regenerated
   `spec/traceability-auto.md`. The spec text does not change: a proposed decision is not in force.
   Text drafted in the spec ahead of a decision is marked "Proposed, not in force" (for example
   Annex P's draft encodings and Annex X3's proposed emulator tests).
2. **Amended before acceptance.** Where a question shows the text leaves room, the decision file
   changes and its question line says what was added, and when.
3. **Answered.** ON8ST answers (the open choices are collected in `analysis/on-answer-sheet.md`).
4. **Accepted.** One commit per decision:
   - the status line becomes `- Status: accepted (<note>); proposed <date>.`;
   - the handover row reads `accepted (<date>)`;
   - two `spec/CHANGELOG.md` entries: the acceptance line and the summary;
   - the spec text and test rows the decision names;
   - the spec header's status line and the design note's "Decisions." line;
   - then the tools as above.

   The spec session drafts each accepted decision's edits as an apply script, and makes these
   commits with them (`analysis/acceptance-plan-0084-0112.md`).

### The apply scripts and the dry-run branches

The apply scripts, one per proposed decision, are the spec session's local drafts in `.work/`.
`.git/info/exclude` keeps them out of the repository: they are tools of that session, not part of
the spec. Two local branches show their result and are never pushed as they stand:
- `applied/all`: every proposed decision with a script applied at its recommended choice, in one
  commit on top of `spec/draft`, for the test bench to read with `git diff`. It is rebuilt after
  each push that changes spec text or a script.
- `accept/all`: the real acceptance as it would be, one commit per decision with the status,
  CHANGELOG and hand edits, built with a dry-run note. On ON8ST's answer it is built again with the
  real note and date, and `spec/draft` moves to it in one review and one push.

## Branches and pushes

- Work goes to `spec/draft` as local commits, one per item. The coordinator session reviews each
  (leak scan, lint) and pushes it.
- `main` takes the spec by a pull request, and only on ON8ST's go (`AGENTS.md` item 6).
- A spec version is a tag (`spec-v1.0`, `spec-v1.1`); the next one is ON8ST's.

## Licence

MIT, as everything in this repository (`LICENSE.md`, the root `LICENSE` and `LICENSES.md`;
decision 0151, 2026-12-24, which supersedes 0018 here). Code contributed to AetherSDR stays
GPL-3.0, as AetherSDR (0018).
