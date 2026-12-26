# HIS gate review 338: spec/draft d367c6da..2d2ed820

Verdict: **CLEARED**, no findings.
Cleared spec/draft head: 2d2ed820.

## Range
- d367c6da is an ancestor of origin/spec/draft 2d2ed820. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed:
  - decisions/0152 (+17 -7);
  - spec/CHANGELOG.md (+7);
  - analysis/r1.0-pr-checklist.md;
  - analysis/release-notes-r1.0-draft.md;
  - the new analysis/spec-1.2-version-note-draft.md (+86).
- No normative text changes: B9.4, status_rates, Annex X1 and T-B9-01 are untouched.
- Saved in .work/clean-room/r338/.
- openg7250 reports ff ok, lint 0 of 609, trace 0 and regmap clean.

## Scans
- Diff token scan hits: CH394, PA-temperature, "latches" (0127's title), "50 MHz" (0128's title), "64 MHz core", HIS-14 and HIS-18. All are cleared names, decision titles, or the gate's own 293 N1 wording.
- Message scan hits: HIS-14 and HIS-18, as above. stock, V1.0.1, V2.0.1, factory: 0.

## Content
- **(1) 0152 (b), decided conditionally as (b1).**
  - Decision item 2 now holds the rule: if the count measures under 10 % margin on the keyed second, High Priority status comes every 2 ms while keyed with the owner's DUC I&Q feeding the DUC.
  - With the radio's own CW, the tune carrier, or no DUC stream, the 1 ms rate stays.
  - The basis line is the one gate review 293 N1 asked for: the emulator count, a floor for the radio and not a radio measurement. HIS-14 and HIS-18 keep their radio check. (b2) is stated as not chosen.
  - A new "Applied (2026-12-26)" paragraph says nothing normative changes yet. The (b1) text (B9.4, status_rates, Annex X1, T-B9-01, Cost) is written only once the 660a2a4e count measures the margin, and only if it is under 10 %.
  - Consequences: at 10 % or more, nothing changes.
  - The CHANGELOG "Decisions:" entry, checklist sections 1 and 3, and release notes sections 2, 4.1 and 6 say the same.
  - Safety under 0023 and 0025: unaffected. Status timing is a spec choice, not a hardware fact. The safety tick's work stays, and the radio check on HIS-14 and HIS-18 is kept.
- **(2) The spec 1.2 version note draft.**
  - I checked all 31 rows of its decisions table (0122 to 0152) with a script against each decision file's title and Status line. Every title, date and choice matches. 0152's row adds the conditional (b1).
  - The "97 entries under Editorial:" matches the "After 1.1" section at d367c6da (97 by script).
  - Section 4 lists what the tag commit changes. That includes the stale header Status line ("after 1.1 also 0122–0128"), which the note names correctly as out of date.
  - The tag itself waits for ON8ST's separate go, and openg7250 cuts it.
  - Checklist section 2 now marks the version decided and keeps the tag as waiting. The release notes name 1.2 "to come".
- **(3) g7250ctl's MIT change.** Its doer is now fw-m4 (ON8ST, 2026-12-26), in checklist section 1 and release notes section 6. "ctl needs the MIT firmware tree first, which fw/v2-m1 carries" is correct: the joint MIT notice is on the firmware tree (0151).
- **(4) 335 N1.** The checklist Status line now reads "as of 2026-12-26". Closed.
- **Clean-room.** Decision bookkeeping and spec terms only. There is no hardware fact, no stock behaviour and no emulator internals.
