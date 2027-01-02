# HIS gate review 634: re/emu 57a35e82..7df9373d (local, read-only)

Range: one commit on emu/timfix, local, from the last cleared emu head
57a35e82 (review 633). The bundle timfix-diag2 covers b54aa164..7df9373d.

Verdict: **CLEARED, no findings**, on one condition: the D2 rerun job's
first step must compile the models and pass both self-checks on m5
before its output counts. The commit was not compiled locally.

## What changed

Diagnostics only, off by default; the counted path is unchanged.
- SOCK_DIAG's exti10_mask line carries v13 (bit 13 as written) and the
  core's pc and lr at the IMR1 write (Agent: `Core()`, `RegIndex`,
  `CpuRegister`, all present in G7250BenchAgent.cs).
- PC_HOOKS' record carries the whole EXTI PR1 word.
- CH394_IRQ_DIAG's int_n line carries sir, simr, ir and imr, the values
  `UpdateIrq` computes INT# from.
- G7250_TRACE_CAP=<n> replaces the const 500 in G7250Gpioe.cs. It is
  used only in two `<` comparisons, so `static readonly` compiles. Unset,
  not a number, or under 1 gives 500.
- Self-checks: `pc_hooks_check.py` (pr1's bits 10 and 13 against the
  pending fields) and `sock_diag_check.py` (v13, pc in flash and lr on
  each mask line; T-EMU-01 with IRQ_DIAG, each int_n low exactly when an
  enabled bit is set).

## Checks made here

- Range: ancestor ok, 0 merges, author and committer on8st, 0 stock
  words, no removed asserts. The hits (exti, EXTI) are emulator-side.
  Everything stays in re/emu.
- **Compile by reading:**
  - `UpdateIrq`'s new locals simr, ir and imr are assigned inside the
    lock on every path before use, so definite assignment holds.
  - The new `IrqDiag` parameter has a default, so existing callers are
    unchanged.
  - TraceCap is not used in a const context.
- **No behaviour change:** INT#'s rule (`pending = (sir & simr) != 0 ||
  (ir & imr) != 0`) is the same expression as before, now with named
  locals. The cap's default is the old constant.

## Notes (no finding)

N1. The int_n self-check compares the logged v with the logged four
values. Both come from the same expression in `UpdateIrq`, so it checks
the log's consistency, not the model's rule against the chip. The rule
stays PROBABLE (HIS 40, F2-Q8, open). Say so in PRODUCT-RUNNER.md, so the
check is not read as model evidence.

N2. My 31 Dec rule on new self-checks (shown failing on the old model)
does not apply here: these check a diagnostic's output format, not a
model behaviour. If one is later used to judge the model, it needs that
A/B.

N3. The rerun's job keeps the compile and both self-checks' output with
D2's evidence in emu's .private.

Cleared emu head: 7df9373d (local, subject to the m5 compile and
self-check step; 620 F1 still open on hw.pcgap).
