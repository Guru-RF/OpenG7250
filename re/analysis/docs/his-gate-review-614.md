# HIS gate review 614: re/emu c72e7554..1957524b (local, read-only)

Range: one commit on emu/timfix (bundle timfix-ss rebuilt at 1957524b),
reviewed from the last cleared emu head c72e7554 (review 612).

Verdict: **CLEARED, no findings.**

## What changed

`re/emu/tests/baseline/status_doc_check.py`, one line and one comment:
the smoke step count now matches `^(?:echo|step) "\[` (multiline) in
`m1_smoke.sh`, where it matched `^echo "\[` only. c72e7554 turned the
step headers into `step "[..."` calls, so the old pattern counted 0 and
the smoke's status_doc step [2zh] failed.

## Checks made here

- Range: ancestor ok, 0 merges, author and committer on8st, leak scan of
  diff and message clean, 0 stock words, no removed asserts.
- Header counts in `m1_smoke.sh`, worktree at 1957524b:
  - column-0 `step "[`: 81; column-0 `echo "[`: 0;
  - indented `step "[`: 7 (the Renode branch [3-4] SKIP and [3] to [4]).
- Before c72e7554 (its parent): column-0 `echo "[` 81, indented 7.
  The fixed pattern counts the same set of headers as the old one did
  before c72e7554, so the check keeps its meaning: 81 = 81.
- `status_doc_check.py` run here from `re/emu` at 1957524b: all nine
  lines ok, "status_doc_check: ok", rc 0. EMU-JOB-STATUS.md says "runs 81
  steps", M1-status.md "now has 81 steps".
- No model, fixture, bench or firmware-facing file touched; no hardware
  fact, no stock behaviour. Nothing for the product side.

## On hds30 (c72e7554)

hds30 ended rc 1, so it is not the whole-smoke pass that emu's push of
b0f35db7..c72e7554 waits for. The in-job rerun of the runner self-check
at load 4 to 5 (76 pass, 0 fail, 3 skip) shows the seven failures were
host-time limits under load, but it does not replace a whole pass. The
planned whole smoke at the head (1957524b or later) is the pass that
counts. A per-row load gate in the runner self-check comes to the gate
as its own commit, with an A/B or a run showing a row still fails on a
real fault when the gate is on.

## Note (no finding)

N1. The count is column-0 headers only; the 7 indented headers in the
Renode branch are not counted, as before c72e7554. If the docs ever mean
"step() calls", the pattern must allow leading space; as they stand,
81 is right.

Cleared emu head: 1957524b (local).
