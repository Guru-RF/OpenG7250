# HIS gate review 286: fw/v2-m4 7fba7df5..95e781b2

Requested by openg7250 on 2026-12-25. One commit, pushed, product side (the firmware): decision
0151 in the firmware. openg7250 asked me to check two things: that no third-party file changed,
and that the notice matches 0151.

## Range checks
- 7fba7df5 (the cleared m4 head) is an ancestor of 95e781b2. The range has one commit and no
  merges. origin/fw/v2-m4 is 95e781b2. Author and committer are on8st.
- 183 files changed, 388 lines in and 392 out, all under `product/firmware/`: 123 in `crates/`,
  50 in `board/`, 6 in `tools/`, plus `README.md`, `DEPENDENCIES.md`, `Cargo.toml` and
  `build.sh`.
- Saved for the record: .work/clean-room/r286/diff.txt, msgs.txt and files.txt.

## Full line
- The log is g7250-fw-m4 .work/logs/rgate-test-95e781b2.log, at 95e781b2 itself.
- 315 "test result: ok", FAILED 0, FULL-LINE-OK 2, eleven ==RUN== and eleven CLIPPY-OK.
- "rgate: ended DONE code 0" and ==COMMIT== 95e781b2.
- The commit message gives the flash as unchanged (slot A 228972, slot B 229004).

## Third-party files
- No changed path lies under `board/vendor/`. The vendored `embassy-stm32-0.6.0` is untouched,
  and its `Cargo.toml` still says `MIT OR Apache-2.0`.
- Every removed licence line was the project's own: 181 times "SPDX-License-Identifier:
  GPL-3.0-or-later" and 165 times "Copyright (C) 2026 ON8ST". No other holder's line was
  removed or changed.
- Outside the SPDX and copyright lines, the diff touches only these:
  - the two `license =` fields;
  - the README's Licence section;
  - DEPENDENCIES.md: the own crates' rows and the intro, and the 0018 SDK section rewritten as
    "Sources of the firmware's own code" (same facts: no vendor SDK, the own CH394Q driver from
    HIS 40 and the public W5500 datasheet);
  - the assert and the doc line in `crates/layout/tests/dependencies.rs`.
  The third-party rows of DEPENDENCIES.md are unchanged.
- No changed file says it was adapted, derived, copied or ported from third-party code.
- At 95e781b2, `git grep GPL` outside `board/vendor` finds only `GPL-2.0-only` in the refused
  list of `dependencies.rs`.

## Clean room
- No code change, and no HIS fact or behaviour changes.
- **Token scan:** CH394 and CH394DS1 in DEPENDENCIES.md. That is the existing source statement
  (HIS 40) in a new heading, and the crate name g7250-ch394. Nothing else.
- **Commit-message scan:** "CH394" (the own driver). Nothing else.
- **Stock words:** "stock" and "factory" appear only in unchanged context lines (the README's
  return to stock, the factory default and factory region of the spec). None is a new line.
- **Safety under 0023 and 0025:** unchanged. There is no code change and the flash is the same.

## Findings
- **F1: the firmware's notice names a holder that 0151 and LICENSES.md do not give for
  `product/firmware/`.**
  - 0151 says: "The holder of each part is in `LICENSES.md`, and a part's own notice names it:
    ON8ST for what ON8ST holds, as before (0018: ON8ST asked that all copyright is held by
    ON8ST)".
  - LICENSES.md at spec b8e73ab9 gives `product/firmware/` as MIT, holder ON8ST.
  - The commit changes the 165 notices from "Copyright (C) 2026 ON8ST" to "Copyright (c) 2026
    Joeri Van Dooren (Guru-RF) and ON8ST". The README and DEPENDENCIES.md say the same.
  - That is the root `LICENSE`'s repository notice, not the firmware part's holder. It adds
    Guru-RF as a holder of code that LICENSES.md gives to ON8ST alone. So the part's notice
    does not match 0151.
  - Two fixes are possible, and the choice is ON8ST's:
    - (a) the firmware lines read "Copyright (c) 2026 ON8ST", as LICENSES.md says, with the
      README and DEPENDENCIES.md to match;
    - (b) ON8ST decides that the firmware is held by both. Then spec changes LICENSES.md's row
      and 0151 first, and the firmware follows after that review.
  - The same question will come up for tb, emu and the website, if their parts use the root
    notice.

## Verdict
FINDINGS F1. There is no clean-room leak, and no third-party file changed. The cleared m4 head
stays 7fba7df5 until F1 is answered.
