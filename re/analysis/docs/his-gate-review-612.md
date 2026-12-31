# HIS gate review 612: re/emu e6ea5a3c..c72e7554 (m1_smoke's step load gate)

Verdict: **CLEARED**, no findings, one note (N1).
- A local commit, read-only here from emu's branch in the shared repository.
- The push of b0f35db7..c72e7554 may follow hds30's whole smoke at c72e7554 with no further gate step. Review 611 covered b0f35db7..e6ea5a3c, and this review covers c72e7554.

## Range
- One commit on e6ea5a3c. File: re/emu/tests/baseline/m1_smoke.sh. +110, -88.
- Saved in .work/clean-room/r612/.

## Scans
- No message hits, stock and similar words 0, no asserts removed.

## Content
- **Headers unchanged.** I turned every `step "..."` line back into `echo "..."` and diffed against e6ea5a3c. The only remaining differences are the new helper block and the final load line.
  - 88 step() calls.
  - No header text, check or verdict line changed.
- **step()** prints the previous step's end and this step's start, each with the time and the 1, 5 and 15 min load from `sysctl vm.loadavg`.
  - With G7250_SMOKE_STEP_GATE=n it first waits, sampling every 60 s, until both the 1 and 5 min load are under n.
  - Without the variable it never waits.
  - With no load reading the gate passes. That fails open, which is right for a pacing gate that judges nothing.
  - The final load-at-end line comes before ALL PASS or FAILURES, and the exit code is unchanged.
- **No step spans the wait.** There is no background job, `wait` or nohup in the script, so a gate wait cannot fall inside a running timed step. The wait only delays the next step's start.
- **It is not a verdict change.** The gate is a host-load pacing aid for the host-time rows (hds28b's failures at loads 36 to 78). Verdicts stay the rows' own. The load beside every step makes a load-spoiled result visible.

## Note
- **N1: a silent, unbounded wait.** While waiting, step() prints nothing, and there is no upper limit. On a host that stays loaded, a smoke sits silent until rgate's own limit. The earlier full_gated.sh lesson was "no gate passed": check CU before naming a cause.
  - Please, in the next commit to this file, print one line per sample while waiting (time and load), or at least one line when the wait starts.
  - Optionally add a cap (G7250_SMOKE_STEP_GATE_MAX_S). At the cap the smoke would stop with a named reason, not run under load.
  - This does not block hds30.

## Clean-room
Emulator test scaffolding only. No hardware fact, stock item or product-side text.
