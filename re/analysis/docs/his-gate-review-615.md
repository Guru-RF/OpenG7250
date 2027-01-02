# HIS gate review 615: re/emu 1957524b..b54aa164 (local, read-only)

Range: one commit on emu/timfix, reviewed from the last cleared emu head
1957524b (review 614).

Verdict: **CLEARED, no findings.** 612 N1 is closed in code. The run
evidence (hds31's first part) is still to come.

## What changed

- `harness/g7250emu/testlist_run.py`: `row_load_gate(tid)`.
  - With `G7250_ROW_LOAD_GATE=<n>`, a row that is not skipped waits
    before it starts, sampling every 60 s, while the 1- or 5-min load is
    at or above n.
  - It writes a line at the start and at the end of each wait, to the
    descriptor in `G7250_ROW_LOAD_GATE_FD`, or else to stderr.
  - `G7250_ROW_LOAD_GATE_CAP_S` (default 43200) caps one wait. At the cap
    the row and every later row become `error`, with the reason named.
  - The gate sits after the skip and bench-directory checks. The row's
    `test_t0`, which the fixture-limit ratio uses, is taken after the
    wait.
- `tests/baseline/m1_smoke.sh`:
  - The step wait prints a line at its start. At
    `G7250_SMOKE_STEP_GATE_CAP_S` (default 43200) it stops the smoke with
    "FAIL step gate cap ..." and exit 1. This closes 612 N1.
  - [7] passes `G7250_ROW_LOAD_GATE="$STEP_GATE"` with descriptor 3 on
    the smoke's output (`3>&1 >/dev/null 2>&1`, applied left to right,
    so only the gate lines reach the output). An empty step gate means no
    row wait.
- `docs/PRODUCT-RUNNER.md`: describes the row gate.

## Checks made here

- Range: ancestor ok, 0 merges, author and committer on8st, 0 stock
  words, no removed asserts. The one scan hit is the log-ring address on
  [7]'s command line. It is unchanged from the old line, is an emulator
  RAM address and stays in re/emu.
- I ran `row_load_gate` here at b54aa164 with a fake clock and fake
  loads:

  | Input | Result |
  |---|---|
  | load under the value | no wait |
  | 1-min load 20, then 3 | one 60 s wait; start and end lines |
  | 5-min load exactly at the value, then under it | waits, then runs (at-or-above holds) |
  | gate 0.01, cap 120, load 5 | the named cap reason after 120 s |
  | a value that is not a number | a named error reason |
  | the variable empty | no wait |

- The step wait's cap counts only the time slept, in steps of 60 s. It
  exits between steps. The smoke has no background processes across
  steps, so nothing is left running when it exits.
- No model, fixture, bench or firmware-facing file is touched, and there
  is no hardware fact or stock behaviour. Nothing goes to the product
  side.

## On hds31's first part (agreed)

This is what my 31 Dec rule asks for:
- T-EMU-96 on e0851993's models with the gate at 16 fails on its own
  verdict;
- with the gate at 0.01 and a 120 s cap, it gives the named cap error,
  and every later row gets the same reason;
- on the head's models with the gate at 16, it passes.

The wait lines must show in the output. Then the whole smoke runs at
b54aa164. The run folders go into emu's .private.

## Notes (no finding)

N1. The runner self-check is `"boot": "per-list"`. While a row waits, the
shared boot's image keeps running, and its emulator adds its own load to
the load being waited on. After a long wait the next row sees an image
that has been up much longer. PRODUCT-RUNNER.md's sentence "its verdict
is unchanged" should say that the gate does not change how a row is
judged. Record each row's wait (seconds, load at start and end) in the
row's result, so the result itself shows it. Today it is only on
descriptor 3 or stderr.

N2. A gate value at or below the load that the waiting emulator itself
adds can only end at the cap. At 16 this cannot happen. A note in
PRODUCT-RUNNER.md on choosing the value would help.

On t38ab: six of six passed on both models. I note that emu reruns the
core-time path with the counters on after hds31. I expect no gate step
unless that rerun comes with a commit.

Cleared emu head: b54aa164 (local).
