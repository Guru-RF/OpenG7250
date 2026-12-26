# HIS gate review 339: spec/draft 2d2ed820..6bf91e4b

Verdict: **CLEARED**, no findings.
Cleared spec/draft head: 6bf91e4b.

## Range
- 2d2ed820 is an ancestor of origin/spec/draft 6bf91e4b. There are three commits and no merges: 890bb05e, 119a4521 and 6bf91e4b.
- Author and committer on all three are on8st <258096273+on8st@users.noreply.github.com>.
- Files changed:
  - spec/network-interface.md (the header Status line; T-A3-81's count);
  - spec/CHANGELOG.md (three Editorial entries);
  - spec/traceability-auto.md (regenerated);
  - design-note.md;
  - product-handover.md;
  - analysis/spec-1.2-version-note-draft.md (section 4).
- Saved in .work/clean-room/r339/.
- openg7250 reports ff ok, lint 0 of 609, trace 0 and regmap clean.

## Scans
- Diff token scan hits: "50 MHz" (0128's title and the existing design-note list), "64 MHz core" (0152's title), the register-map push period (0140's title) and T-A3-81's existing row text. All are decision titles or existing spec text.
- Message scan: no hits. stock, V1.0.1, V2.0.1, factory: 0.

## Content
- **890bb05e, the header Status line.** It now reads "after 1.1 also 0122–0152, accepted by ON8ST between 2026-12-06 and 2026-12-25 (0152 (b) decided conditionally on 2026-12-26)", and names the 1.2 tag as decided, cut before the r1.0 PR on ON8ST's go. This matches review 338's record. Version note section 4 now says the corrected line moves under 1.2 at the tag. That replaces the "stale" remark I noted in 338.
- **119a4521, product-handover and design-note.**
  - product-handover's table gains rows 0129 to 0152. I checked all 24 by script against the 1.2 version note, whose rows 338 checked against the decision files: every title and acceptance date matches, and the choices shown agree.
  - The numbers paragraph reads 0001 to 0152, with the conditional 0152 (b) and the 1.2 tag.
  - design-note's Decisions point reads 0001–0152 accepted, adding "0129–0152 from 2026-12-09 to 2026-12-25", with the 24 subjects in order. Each matches its title.
  - traceability-auto.md was regenerated: 0128 and 0152 now cite the header.
- **6bf91e4b, T-A3-81.** "Each of (a) to (c) at least 100 times" becomes: (a) at 500 ms, (a) at the written 100 ms, (b) and (c) each at least 100 times, so (a) has at least 200 in all, and each timeout has its own bound (KEYED_TIMEOUT to KEYED_TIMEOUT + 10 ms).
  - This makes the requirement stricter, not looser: the old wording could be read as 100 for (a) across both timeouts. Every bound, latest-time rule and random-phase rule is unchanged.
  - It is labelled editorial as tb's question and "as the bench runs". A clarification that only raises the count is acceptable as editorial.
- **Clean-room.** Decision bookkeeping and a test count only. There is no hardware fact, no stock timing and no emulator internals.
