# HIS gate review 471: fw/v2-m4 0b530496..d975f532 (build.sh and tools)

Verdict: **HELD on N1**, the app-B image moving with no code change, under the rule set in 439. The build.sh change itself has no findings.
The cleared fw/v2-m4 head stays 0b530496.

## Range
- 0b530496 (cleared in 470) is an ancestor of origin/fw/v2-m4 d975f532. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+30 -3): build.sh, tools/README.md and tools/test_repro_guard.sh.
- Saved in .work/clean-room/r471/.

## Full line
Its own log shows 325 ok with none failing, 12 CLIPPY-OK, FULL-LINE-OK, no FAILED, `==COMMIT== d975f532`, and DONE code 0.

Flash A is 225036 and B is 225036: B is 32 under 0b530496's 225068, with no product code changed.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## The build.sh change
- The `--repro` copy at `/tmp/g7250-build-<commit>` already had `trap 'rm -rf "$dir"' EXIT`. This commit adds `trap 'exit 129' HUP`, `trap 'exit 130' INT` and `trap 'exit 143' TERM`, so a stop by any of those leaves through the EXIT trap and removes the copy. Only KILL leaves it, and the next `--repro` of that commit removes it first (the existing `rm -rf "$dir"` before the copy).
- **Safe:** the only path removed is `"$dir"`, which is always `/tmp/g7250-build-<rev>`, a fixed prefix in the system temp folder. It can never be empty or name a wider path.
- `G7250_REPRO_HOLD=1` waits after the copy is made, for the test only.
- tools/test_repro_guard.sh shows a build stopped by TERM after its copy leaves none, with the guard's three old cases. fw-m4 reports it passed on rgate.
- This is the build tool, not the image. It changes no product code.

## Note
- **N1. App B moved 32 bytes with no code change.** fw-m4's explanation is that the `--repro` path holds the commit id, which enters cargo's hashes of ../crates. That is the same mechanism as 432 (a hash that renames codegen units and symbols, moving the alignment gaps), and plausible.
- 439 set the rule: a "no product change" commit's section-size change is checked function by function before it is accepted.
- **What clears 471:** fw-m4's symbol diff of the two app-B ELFs (0b530496 against d975f532, both `--repro`, nm, hash suffix removed), showing:
  1. the same set of functions;
  2. every function the same size;
  3. function bytes equal.
- If all three hold, 471 clears with a one-line follow-up. If a function differs, I review it.
- The keying candidate set stays 08e38ede. This commit is in no set, so nothing waits on it.

## Clean-room
The build tool of our own firmware. No stock behaviour.
