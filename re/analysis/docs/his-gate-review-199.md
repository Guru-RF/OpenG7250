# HIS gate review 199: fw/v2-m4 153de4a2..dd75b1e3 (a test helper for clippy; clippy runs now in the log)

Requested by openg7250, 2026-12-20. Range on origin, fetched. Cleared HIS base: his/next 4333c01a.

## Range

- 153de4a2 is an ancestor of dd75b1e3; one commit, no merges, author and committer on8st.
- One line in crates/radio/tests/emu_keys_ptt.rs: the test helper `phase()` now uses
  `(hz << 32).div_ceil(DSP_CLOCK_HZ)` in place of `((hz << 32) + DSP_CLOCK_HZ - 1) / DSP_CLOCK_HZ`.
  That is the same value wherever the old form does not overflow, which covers every frequency the
  test uses. Test code only; no firmware or spec change.

## Scans

Token scan: no hits. Commit-message scan: no hits.

## Test log

fw-m4's rgate-test-dd75b1e3.log:
- "test result: ok" x294, FAILED x0, "rgate: ended DONE code 0", ==COMMIT== dd75b1e3.
- Ten ==RUN== lines and ten CLIPPY-OK. These are the workspace clippy, the measurement, emu-keys,
  emulator-fpga-bus and combined crate runs, and the five release app runs (plain, measurement,
  emu-keys, emu-ddc0, emu-keys-ddc0), each with -D warnings.
- FULL-LINE-OK appears twice: once after the tests and once in the closing summary after the size
  lines. Both are the runner's own lines.

The runner fix (passing clippy output now shown) is in fw-m4's runner, outside this range. It
makes the log show what FULL-LINE-OK already required. From now on I also check for ten ==RUN==
and ten CLIPPY-OK.

## Verdict

CLEARED, no findings. Cleared fw head dd75b1e3.
