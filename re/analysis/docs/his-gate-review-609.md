# HIS gate review 609: spec/draft d16856a9..5eb8a75e (release notes draft, 4.3)

Verdict: **CLEARED**, no findings, one note (N1, wording only).

## Range
- d16856a9 is an ancestor of origin/spec/draft 5eb8a75e. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- File: product/spec/analysis/release-notes-r1.0-draft.md. +15, -1: the header's update list and two items in 4.3.
- No normative text is touched, so the id count (612) and the trace are unaffected.
- openg7250's own run: rv 0 findings, trace 0, scan clean. Saved in .work/clean-room/r609/.

## Scans
- No message hits, stock and similar words 0, no asserts removed.

## Content
- **The DL1 fault for hosts** matches A3.10 as it stands at d16856a9 (review 606):
  - `INTERNAL_ERROR`, class 2, cleared only by a reset, logged `dl1-cycle-counter`;
  - TX blocked;
  - DDC0 stopped until the reset, with its losses in `rx_lost`;
  - the rest of receive and the management channel go on.
- **The no-sleep requirement** and its verification also match A3.10: the image check and the source pin of fw/v2-m4 08fa2302.
  - "A radio that idles between interrupts cannot raise it" is the requirement's intended effect, and it is fair as a host-facing summary.
  - 08fa2302 is named as the verifying firmware, not as a release. The radio hold on it is unchanged by this text.
- **`wdg_gap_max_ms`** sits under the existing sentence that entries after Table M-6 are the firmware's own. It states:
  - it is a lower bound only on the radio;
  - the reason: a time base that may stop while the core sleeps;
  - the direction: a gap reads short, never long, so a high reading is real;
  - that it is never to be cited as the refresh margin, because the bound is the independent watchdog's own period.
  - This matches my answer of 31 Dec. The 2.177 s figure is A3.10's, the period at the LSI's slowest (HIS-13).
- The header entry is dated 2026-12-31 and placed among the 12-28 and 12-27 entries. The list is not in date order anyway, so this is cosmetic.

## Note
- **N1 (wording, for the next edit of this file):** the source given is "the gate's conditions after review 605". The conditions were my answer of 2026-12-31 to openg7250's question on fw-m4's ab14a0d7 notes, not part of review 605. Review 605's N1 was the emulator's lag.
  - Suggested wording: "the gate's answer of 2026-12-31 (after review 605 N1)".
  - Optionally say "at most 2.177 s", since 2 s is the nominal figure.
  - No re-review is needed for that edit alone.

## Clean-room
- Host-facing text drawn from spec A3.10 and the firmware's own stats.
- The only hardware basis is generic core behaviour (a counter that may stop in sleep) and the LSI range already cleared under HIS-13.
- No stock behaviour, sequence or value. No emulator detail.
