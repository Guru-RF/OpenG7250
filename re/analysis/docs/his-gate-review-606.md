# HIS gate review 606: spec/draft edb77ad1..d16856a9 (A3.10 DL1, spans inside one handler entry)

Verdict: **CLEARED**, no findings.

## Range
- edb77ad1 is an ancestor of origin/spec/draft d16856a9. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files: product/spec/spec/network-interface.md (one paragraph, A3.10) and product/spec/spec/CHANGELOG.md (one editorial line). +5, -1.
- Saved in .work/clean-room/r606/.

## Scans
- Token hits: only the paragraph's existing 0149 budget sentence, unchanged.
- No message hits, stock and similar words 0, no asserts removed.
- openg7250's own run: rv 0 findings, 612 ids, trace 0, scan clean.

## Content
- **The requirement.** Inserted after "a stop that persists is found again after the start (0089)":
  - Every span the fail-safe judges MUST start and end inside one entry of the sample-ready handler.
  - There MUST be no sleep of the core (WFI or WFE) between the span's start and its end.
  - So a time base that stops while the core sleeps cannot raise `dl1-cycle-counter` on a radio that idles between interrupts.
  - This matches my statement after review 604.
- **The verification** matches what review 604 checked on fw/v2-m4 08fa2302:
  - check-no-sleep-in-handler.py at the build of every image set. Every WFI and WFE lies in the thread-mode executor's idle loop, which runs only when no handler is active.
  - forbidden.rs pins the judged spans to one handler entry and forbids WFI, WFE and sleep-on-exit in the firmware's sources. Review 604 lists these as no WFI, WFE or SLEEPONEXIT.
- **The CHANGELOG line** says the same thing under "After 1.1, Editorial". It adds no new id, so 612 ids still holds.
- **Not changed.** The informative text stays informative: the time base and how a stop is found are the firmware's. The fault effect, code 19 and T-A3-83 are unchanged.

## Clean-room
- The paragraph adds our own firmware's design rule and its checks.
- The only hardware basis is generic core behaviour: a counter may stop in sleep, and WFI, WFE and sleep-on-exit are core instructions or modes. Neither is a G7250 value.
- No stock behaviour, sequence, timing or value. No emulator detail: the text speaks of "a radio that idles", and does not mention the emulator's time fault.
