# HIS gate review 197: fw/v2-m4 24da722c..4b223e1c (three flash savings)

Requested by openg7250, 2026-12-20. Range on origin, fetched. Cleared HIS base: his/next 4333c01a.

## Range

- 24da722c is an ancestor of 4b223e1c; three commits (bfbc9c18, 25ee5147, 4b223e1c), no merges.
  Author and committer on8st on each.
- Files: console.rs, app main.rs and net.rs, radio pushed.rs, forbidden.rs. No product/spec
  change.

## Scans

- Token scan: three hits, all "let the reply leave the CH394" comments that were already there
  and only moved to the new call. Commit-message scan: "register" x3 (pushed event registers).
  No HIS or stock content.

## Content

- bfbc9c18: `println!` now calls `console::print_line(format_args!(..))`, out of line. It runs
  `write_fmt(args)` and then `write_str("\n")`, and `write_str` turns the "\n" into "\r\n" as
  before. So the bytes and their order are the same as `writeln!`. println! still only fills
  the ring, as review 194 found. forbidden.rs pins the macro and the function.
- 25ee5147: `pushed::Events::add` gets `#[inline(never)]` only. The body is unchanged.
- 4b223e1c: `crate::after_ms(ms)` returns `Timer::after_millis(ms)` from an out-of-line
  function, and every call site awaits it at once. So the deadline is taken at the call, the same
  as before. There are 18 sites in net.rs and one in main.rs (console_pump). No `Timer::after`
  is left in app main.rs except inside after_ms. The DRDY path and the safety tick do not use it.
  The forbidden.rs guards that pin the reply flush, the commanded reset's 20 ms, rf_gone_wait and
  address_change follow the new name with the same order and structure.
- Safety (0023, 0025): code placement only. No key, limit, order or bound changes, and the timed
  waits keep their values.
- Flash: slot A 227700 (86.9 %).

## Test logs

fw-m4's rgate-test logs for bfbc9c18, 25ee5147 and 4b223e1c: each "test result: ok" x285,
FAILED x0, FULL-LINE-OK, "rgate: ended DONE code 0", and the right ==COMMIT==.

## Verdict

CLEARED, no findings. Cleared fw head 4b223e1c.
