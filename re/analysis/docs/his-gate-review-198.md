# HIS gate review 198: fw/v2-m4 4b223e1c..153de4a2 (host test of B10.5's keyed timeout as f4b990b6 reads it)

Requested by openg7250, 2026-12-20. Range on origin, fetched. Cleared HIS base: his/next 4333c01a.

## Range

- 4b223e1c is an ancestor of 153de4a2; one commit, no merges, author and committer on8st.
- One new file: crates/radio/tests/keyed_timeout_b10_5.rs (433 lines,
  `#![cfg(feature = "emu-keys")]`). No firmware source, board or spec change.

## Scans

- Token scan: three hits in the test's board stand-in (`bias_safe`, `chain_a.latched`) and "DUC0
  at 14.2 MHz". These are cleared names and a test frequency. Commit-message scan: no hits.
- The test's P_rf_off 500 mW and t_rf_off 30 ms are the emulator build's simulated P-RF-3 values
  (Annex P), not HIS or stock values.

## Content

- The test drives the real KeyPath, TxCore, UnkeyRun and relay logic with a stand-in board. It
  uses tb's set, sequence number 0 as tb sends it, and read_bounds' keyed-192 time model. It
  checks B10.5 as spec f4b990b6 reads it, at three pass periods and many start phases:
  - Guard mode: RF off at KEYED_TIMEOUT to KEYED_TIMEOUT + 10 ms after the last acted packet,
    never before; SEND between t_rf_off and t_rf_off + 10 ms after RF off.
  - Threshold mode: the same RF-off bound; SEND within 10 ms of the first reading below P_rf_off.
- The assertions are the spec's bounds as written (cleared in review 196). They are not looser.
  Each mode asserts more than 100 trials.
- Safety: test only. No firmware behaviour change.

## Test log

fw-m4's rgate-test-153de4a2.log: "test result: ok" x294 (285 plus this file's new runs),
FAILED x0, FULL-LINE-OK, "rgate: ended DONE code 0", ==COMMIT== 153de4a2. From now on the
expected "test result: ok" count is 294.

## Verdict

CLEARED, no findings. Cleared fw head 153de4a2.
