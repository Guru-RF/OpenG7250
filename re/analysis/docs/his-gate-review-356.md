# HIS gate review 356: ctl/mit-m4 eca1d1f6..4bb0cd62

Verdict: **CLEARED**, no findings. Two notes (N1, N2).
Cleared heads:
- ctl/mit-m4 4bb0cd62, a new work branch over ctl/main eca1d1f6 (cleared in review 66).
- fw/v2-m4 ef9bbf45. The merge brings in two fw-m4 commits past the cleared 41170c07, checked here.

## Range
- First-parent history over ctl/main eca1d1f6 has three commits:
  - df0bb07b merges fw/v2-m1 41170c07;
  - 4303d27a is the g7250ctl MIT change;
  - 4bb0cd62 merges fw/v2-m4 ef9bbf45.
- All three are by on8st <258096273+on8st@users.noreply.github.com>, as author and committer.
- **The merges are clean.** `git merge-tree --write-tree` of each merge's two parents gives exactly the merge's own tree:
  - df0bb07b: 787e368e;
  - 4bb0cd62: e5087416.

  So neither merge carries a change of its own.
- **Old-address commits.** The 29 commits in the range with the old author address are all on origin fw branches already (checked with branch --contains). The merge brings in nothing new to Guru-RF.
- **The fw content brought in:**
  - 41170c07 was cleared in review 345.
  - a977e4b8 moves the doc comment back (345 N1, now closed; comments only).
  - ef9bbf45 sets `authors` to both holders in product/firmware/Cargo.toml and board/Cargo.toml (+2 -2).
  - fw-m4's full line at ef9bbf45 (rgate-test-ef9bbf45.log): 325 "test result: ok", none with failures; FULL-LINE-OK 2; eleven ==RUN== and eleven CLIPPY-OK; no FAILED; ==COMMIT== ef9bbf45; flash A 225068 and B 225100, unchanged from 41170c07; "rgate: ended DONE code 0".
- **4303d27a** changes 118 files, all under product/tools/g7250ctl/:
  - 114 SPDX lines (105 `//`, 9 `#`);
  - 113 copyright lines (105 and 8), now "Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST";
  - Cargo.toml license MIT, with both holders as authors;
  - a new LICENSE;
  - package.sh, README, DEPENDENCIES.md, tests/dependencies.rs and CHANGELOG.
- Saved in .work/clean-room/r356/ (diff-ctl.txt, diff-fw.txt, msgs.txt).
- openg7250 reports ctl's line at 4bb0cd62:
  - check.sh ok, 865 passed, 0 failed;
  - package.sh exit 0;
  - cargo fmt --check fails identically on ctl/main, with no new diffs.

## Scans
- Diff token scans (the ctl change and fw 41170c07..ef9bbf45): no hits.
- Message scan (the three first-parent commits and the two fw commits): no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: one, and it is replaced. tests/dependencies.rs's protocol-crate assert now expects "MIT", which matches the merged tree, where product/firmware/Cargo.toml says license = "MIT" and crates/proto takes the workspace value. The negative `!accepted("GPL-2.0-only")` stays.

## Content
- **LICENSE.** It is byte-identical to spec/draft's root LICENSE (same blob), with the joint notice. This matches decision 0151 and ON8ST's "both everywhere".
- **What GPL remains under product/tools.** I searched the whole tool folder. Three places remain, all correct:
  - the new CHANGELOG entry ("in place of GPL-3.0-or-later");
  - r-efi's "MIT OR Apache-2.0 OR LGPL-2.1-or-later" row, which g7250ctl takes as MIT;
  - the negative assert.

  The CHANGELOG history is left as written.
- **package.sh.** It refuses unless LICENSE starts with "MIT License", and it puts LICENSE at the top of the package. GPL_TEXT and the LICENSES/ path are gone. The crate licences still go under licences/.
- **DEPENDENCIES.md.**
  - The proto row is MIT.
  - The question to the owner about the protocol crate is removed, which is right now that the firmware is MIT.
  - The Unicode-3.0 note on unicode-ident stays.
- **Confined.** Nothing outside product/tools/g7250ctl/ is touched by 4303d27a.
- **Clean-room.** Licence text and headers only. No hardware fact, no stock behaviour. D1, D2, 0023 and 0025 are not touched.

## Notes
- **N1. The root LICENSES.md on this branch is still ctl/main's.** It says g7250ctl is "GPL-3.0-or-later, ON8ST" and the firmware is "not yet set". spec/draft's LICENSES.md already has the MIT rows for both. The root file is spec's to lead, so ctl/mit-m4 is right not to change it. But until the trees meet, this branch contradicts itself. Take LICENSES.md from spec/draft when the branches come together at the PR.
  - spec's g7250ctl row names `LICENSE` (the root one) and DEPENDENCIES.md. It could also name the tool's own `product/tools/g7250ctl/LICENSE` now that the package ships that file.
- **N2. Leak-allow at the PR.** openg7250 keeps leak-allow and leak-check on the merged tree for the PR. The psen2.rs entry is still needed, as reported on 2026-12-25 (ctl leak recheck notes); 4303d27a does not change psen2.rs beyond its header.
