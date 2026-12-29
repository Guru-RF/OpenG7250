# HIS gate review 543: fw/v2-m4 21e6ffb8..0d703a38 (one cargo workspace, the fixed --repro path)

Verdict: **CLEARED**, no findings, three notes (N1 to N3). Cleared fw/v2-m4 head: 0d703a38.
- This is the fixed --repro path I asked for under 542 N2, in fw-m4's option (b).
- No firmware source changed. Every image section is the same size at the same address. Only the order and the `.Lanon` names moved, once.

## Range
- 21e6ffb8 (cleared in 542) is an ancestor of origin/fw/v2-m4 0d703a38. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+1188 -1410): Cargo.toml, Cargo.lock, DEPENDENCIES.md, README.md, build.sh, dependencies.rs, forbidden.rs; board/Cargo.toml and board/Cargo.lock removed.
- Saved in .work/clean-room/r543/.

## Full line (rgate my968gsd, fw-m4's log)
- `==COMMIT== 0d703a382104df2dc3c5c5cae4801977e3db956b`.
- 325 "test result: ok", none failing, 12 CLIPPY-OK, FULL-LINE-OK twice, no FAILED, "rgate: ended DONE code 0".
- 13 `==RUN==` lines: the 12 clippy runs plus a new timing line ("host release tests 57 s"). See N3.
- Release flash: A 224908, B 224908, both unchanged from 21e6ffb8.

## Scans
- Diff token scan: only lines moved from board/Cargo.toml into Cargo.toml (the HIS 10, 15 and 85 comments and the embassy-stm32 features, all already cleared) and DEPENDENCIES rows. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- **Removed asserts:** one changed and none lost. The patch.crates-io assert now reads the one manifest at `board/vendor/embassy-stm32-0.6.0`. The two lockfile licence tests become one on the one lockfile, and the gpio-init-analog assert stays.

## Content
- **Lockfile:** I parsed the old pair (Cargo.lock and board/Cargo.lock) and the new Cargo.lock. Both hold 139 packages, the same in name, version, source and checksum, with none only on one side.
- **Manifest:**
  - The board's `[workspace.dependencies]`, `[profile.release]`, `[profile.dev]` and `[patch.crates-io]` moved in unchanged, except for their paths.
  - The default members are the old host members, so `cargo test` and clippy 1 cover the same crates as before.
  - `board/vendor` is excluded.
  - The host's `cargo test --release` now builds with the board's release profile, which has overflow checks and fat LTO. That is stricter than before.
- **build.sh:**
  - The copy goes under `$TMPDIR`, one folder per job, so no lock is needed. This meets my condition that two jobs never share a folder.
  - A cargo config at the copy's top adds `--remap-path-prefix=<copy>=/g7250-build` for the target only. Cargo joins it with board/.cargo/config.toml's rustflags.
  - Every board `cargo build` names `--target-dir` under board/target, since the workspace root's target folder is now the default.
  - BUILD.txt's "built in" gives the fixed name under --repro.
- **Section compare (fw-m4's report against 21e6ffb8's set):**
  - Every section has the same size and address.
  - The same 567 `.text` functions, with the same sizes. The alignment gaps are the same (76).
  - The vector table is equal once its code pointers are mapped. The 281 `.rodata` objects have the same sizes.
  - Under the 439 rule as set in 542 N2, the content sections did not change, so this needs no further compare.
- **Repro:** I hashed both sets myself, 0d703a38 and run1-0d703a38, from two jobs in two folders. All 54 files are the same across repro, emu-keys, emu-ddc0 and emu-keys-ddc0. BUILD.txt says "built in: /g7250-build/product/firmware".

## Notes
**N1. A stale pointer.** board/vendor/README.md still says the patch is "in `board/Cargo.toml`". It now lives in Cargo.toml at the firmware root. Fix it when the file is next touched.

**N2. The ELFs carry the builder's cargo home (this predates the commit).**
- The debug information in every ELF holds the cargo registry path of the builder's user. That is 107 strings in app A, under the job user's home.
- The .bin, .g7pk and first-install images hold no path, so what is flashed is builder-independent.
- But SHA256SUMS lists 11 ELFs. So "the same images on any builder" (the README, and build.sh's own comment) holds only for builders with the same cargo home. Both repro jobs ran as the same user, so that case was not tested.
- A second remap (`$CARGO_HOME=/cargo`, and the toolchain's source path if one appears) would make the claim true. Otherwise the README should say the sums are equal for one cargo home. This blocks nothing.

**N3. The expected full line changes.**
- From 0d703a38 on, the full line is fw-m4's one-workspace form. Clippy 1 runs on the default members, because `--workspace` would take the board crates onto the host. The old script fails on this tree (stm32-metapac on the host, fw-m4's two-ws log).
- What I expect now: 325 ok, **13 `==RUN==`** (12 clippy plus the host release timing line), 12 CLIPPY-OK, FULL-LINE-OK twice, DONE 0.
- The script's own `rm -rf /tmp/g7250-build-<rev>` now points nowhere (the copy is under $TMPDIR). That's harmless, because build.sh removes its own copy, but it's worth tidying.

## Clean-room
Build and test tooling of our own firmware. No stock behaviour.
