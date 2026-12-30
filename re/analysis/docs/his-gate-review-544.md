# HIS gate review 544: spec/draft 77fa90b2..cfd6d679 (A3.10 DL1, informative, choice (a))

Verdict: **FINDINGS** (F1), and one nit (N1). The cleared spec/draft head stays 77fa90b2.

## Range
- 77fa90b2 (cleared in 541) is an ancestor of origin/spec/draft cfd6d679. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+7 -1): CHANGELOG.md and network-interface.md (A3.10).
- spec's rv: lint 0 findings, 609 ids, trace 0, scan clean, no assert removed, no test id added.
- Saved in .work/clean-room/r544/.

## Scans
- Diff token scan: no hits beyond the A3.10 line itself. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.

## Content
A3.10 gets an informative paragraph after B11.7 (DL1):
- The 500 µs budget of each 1 ms slice counts the sample service, as before, so 0149's figure at 192 ksps stands. That matches 535: `svc < DRDY_BUDGET_US`, counted from 0 in each slice.
- The firmware keeps a second count, of the vector's whole time, shed entries included and carried across slices, against a cap only a storm reaches. That also matches 535: `busy < DRDY_VECTOR_CAP_US`, with a vector peak of 618 to 683 µs at normal load against 750.
- The cap is called a firmware design value under A3.10, not a spec figure. That is right: the 750 µs is fw-m4's chosen value.
- The cause it cites (fw-m4's finding on 987f7d80: the DRDY vector starved thread mode, and the IWDG reset the processor) is as reviewed in 523 to 535.

## Finding
**F1. "At least 20 %" of each millisecond is stronger than what was shown.**
- 535 N1 found that with 900 µs blocks back to back (emu's T-B6-09 shape) the floor is 19 % of every 8 ms. That is below the 20 % per-ms assert's figure, which holds only for the per-entry form.
- Item 8's storm-at-floor run in that worst form has not run yet.
- So the spec paragraph states a figure that the worst known form does not meet, and that no run has shown.
- **Fix, either way:**
  - drop the number and say thread mode keeps a share of each millisecond, the share being a firmware figure judged by the storm-at-floor run; or
  - give it as the firmware's figures: at least 20 % of each ms for entries of up to a slice, and 19 % of every 8 ms with 900 µs blocks. Both are firmware figures, not spec ones, like the cap.

## Nit
**N1. CHANGELOG.** The CHANGELOG line ends "Held for gate review 535". The gate review of this text is 544, and the choice (a) itself was 535. Name it as "the gate's choice (a), review 535; reviewed in 544", or drop the "Held" sentence when it lands.

## Clean-room
Spec text on our own firmware's design. No stock behaviour.
