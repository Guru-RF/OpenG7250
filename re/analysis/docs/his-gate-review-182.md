# HIS gate review 182

- Range: fw/v2-m4 13c87bad..3683aa56 (one commit, no merges). 13c87bad is an ancestor of 3683aa56.
- Cleared HIS base: his/next 40d38eb1.
- Verdict, code part: **CLEARED, no findings.** Cleared fw/v2-m4 head 3683aa56.
- The images at 3683aa56 follow as an addendum to this doc.

## Log

fw-m4's rgate-test-3683aa56.log has:

- "test result: ok" ×285 and "test result: FAILED" ×0;
- FULL-LINE-OK;
- "rgate: ended DONE code 0";
- "==COMMIT== 3683aa56...";
- "rgate-job: og7250 at 3683aa56".

## The commit: a flash win with no change in behaviour

- `crate::now()` and `crate::now_ms()` (main.rs, `#[inline(never)]`) replace every `Instant::now()` and its `.as_millis()` in board/app. `now()` returns `embassy_time::Instant::now()`, the same clock.
- `#[inline(never)]` is added on `net::step` and `crate::since`.
- The DRDY service (rx.rs) keeps embassy's `Instant::now` inlined, so nothing in it calls out. Only a comment line is added there.

### Mechanical check

I mapped every removed line through the rename:

- `embassy_time::Instant::now` → `Instant::now`;
- `Instant::now().as_millis()` → `crate::now_ms()`;
- `Instant::now()` → `crate::now()`;
- whitespace removed.

After that mapping, every removed line in every file equals an added line. The lines left over are only:

- the two new functions and their comments (main.rs);
- the `#[inline(never)]` lines and their comments (main.rs, net.rs);
- the rx.rs comment;
- telemetry.rs's unused `use embassy_time::Instant`, removed.

The 28 layout-guard lines in forbidden.rs are the same text replacement. This confirms fw-m4's own check.

### RAM routines

- The flash erase and program routines are in board/common/src/flash.rs, which this commit does not touch. They run from RAM.
- check-ramfunc.sh, run by build.sh for each image, rejects any branch out of RAM from them. The image addendum will show that it ran.
- The `.dtcm` and `.sram4` sections in board/app hold data, not code that calls the clock.

### Timing

An out-of-line call costs a few cycles a site. That is far below the bounds of reviews 171 and 174, which were measured on the emulator, and the full line passes.

## Scans

- The token scan of `git diff 13c87bad 3683aa56` gives 3 lines: the TXC waits of SPI1 and SPI2 (RM0468 SPI_SR), already in fw (pa_dac.rs, spi1.rs) and in the layout guard. Only the clock call in them changed.
- The commit-message scan: no hits.
- No stock-firmware content and no local paths.

## Safety (0023, 0025)

- The same clock is read in every place, and no logic changes.
- The bounded TXC waits keep their bound.
