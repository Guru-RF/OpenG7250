# HIS gate review 563: fw/v2-m4 0d703a38..9741007a (542 N1, 543 N1 to N3)

Verdict: **CLEARED**, no findings. 542 N1 and 543 N1 to N3 are closed. Cleared fw/v2-m4 head: 9741007a.

## Range
- 0d703a38 is an ancestor of origin/fw/v2-m4 9741007a. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+19 -10): README.md, board/vendor/README.md, build.sh and crates/safety/src/keypath.rs (tests only).
- Saved in .work/clean-room/r563/.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0. **Removed asserts:** none.

## Full line (fw-m4's log for 9741007a)
- ==COMMIT== 9741007a01c3.
- 325 "test result: ok", 0 FAILED, 12 CLIPPY-OK, FULL-LINE-OK twice, 13 ==RUN== lines.
- rgate: ended DONE code 0.
- Flash: A and B each 224908 of 262144 (85.8 %). That equals 0d703a38's padded total. Rule 439 as amended at 542 asks for no function compare: there is no code change, and fw-m4 reports the same sections, sizes, crate hashes, function order and 281 .rodata objects.

## Content
- **543 N1, closed.** board/vendor/README.md names the workspace Cargo.toml's `[patch.crates-io]`.
- **543 N2, closed.** `--repro` adds a second `--remap-path-prefix`, the cargo home (`$CARGO_HOME`, else the home's .cargo) to `/cargo-home`, beside the copy to `/g7250-build`. README 'Build' says no builder path is in any image, debug information included.
  - fw-m4 checked 0 builder-path strings in the ELFs and bins of app A, app B, boot and emu-keys (there were 107 in app A and 21 in boot before).
  - The only differences are the embedded revision, the header CRCs, and the string order that follows from them.
  - That count is fw-m4's. I re-check it on the next image set (strings over the ELFs for the home and the copy path).
- **542 N1, closed.** Source::Atu is in the pin's last loop. Each source gets a TxCore armed with a calibration holding AtuParams (without it the tune key's permit is NotCalibrated, refused earlier). A permit is issued, the board's key returns false, and check() finds no pin moved. So FactsPending refuses the tune key at the board, like PTT, CWX and the network key. time_limit_ms 10000 is a test value, not a hardware fact.
- **543 N3, closed.** The 13 RUN lines are in fw-m4's scripts only, and this log shows 13.

## Clean-room
Build scripts, documentation and host tests of our own firmware. No stock behaviour; no hardware value added.
