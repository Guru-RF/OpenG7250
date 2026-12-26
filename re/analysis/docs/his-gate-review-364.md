# HIS gate review 364: emu/bench 83699d52..a01e4f21

Verdict: **CLEARED**, no findings. 283 N1 is closed. One note (N1).
Cleared emu/bench head: a01e4f21.

## Range
- 83699d52 is an ancestor of origin/emu/bench a01e4f21. Three commits, no merges.
- Author and committer are on8st <258096273+on8st@users.noreply.github.com> on all three.
- Six files changed (+218 -73), all under re/emu/:
  - docs/PRODUCT-RUNNER.md;
  - harness/g7250emu/testlist_run.py;
  - models/csharp/G7250BenchAgent.cs;
  - tests/baseline/duc_fifo_check.py, irq_probe_check.py and m1_smoke.sh.
- Nothing outside re/emu/, and no home paths in the diff.
- Saved in .work/clean-room/r364/.
- openg7250 reports the whole smoke at a01e4f21 passed:
  - M1 smoke all pass;
  - runner self-check 71 pass, 0 fail, 3 skip;
  - T-EMU-61 5 of 5;
  - no crash reports.

## Scans
- Diff token scan: MCU register names and addresses (EXTI CPUIMR1 and RTSR1, NVIC ISER1, the GPIOE model, PE10's DRDY edges, IRQ 40 and line 10), in re/emu only.
  - These are the emulator's own model of the processor, from ST's and Arm's public documents. PE10 as DRDY is cleared HIS.
  - Emulator behaviour stays on the RE side, as the role requires. Nothing reaches his/ or product/.
- Message scan: PE10, EXTI, GPIO, in the same sense.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.
- Not V2.0.1-driven, so the stock-run rule does not apply.

## Content
- **fcde3d73, duc_fifo_check.** A mark's answer is now the next line, up to the next mark, that is neither a prompt "(...)" nor a Renode log line "[...]". Before, a "Machine paused." log line could be read as the answer. A Renode run past the 240 s timeout now prints a note.
  - This closes 283 N1: the smoke's empty duc_fifo log at 83699d52, which was this parse and a loaded host.
  - Results: 10 of 10 on m5 at load 13 to 16.
- **8511a0ed, G7250_IRQ_PROBE_LIGHT.** It is diagnostics only and off by default, and it installs no entry or return hooks.
  - It uses 10 ms buckets. Each bucket gives the GPIOE model's DRDY edges at PE10 and its blocks, exception 71 samples, and EXTI IMR1 and RTSR1 and NVIC ISER1 as first and last values, with change counts.
  - The probe words grow from 8 to 12, still limited to RAM 0x20000000 to 0x3FFFFFFF.
  - It only reads: no write to the machine.
  - irq_probe_check runs T-EMU-82 both full and light.
- **a01e4f21, the runner's address wait in radio time.**
  - An image error ("no IP address") now needs both 180 s of emulated time, counted from the first clock answer, and 180 s of host time.
  - The wall cap G7250_BOOT_WALL_CAP_S (default 1800 s, never below 180) is a runner fault that names the radio time and the load. It is not an image result.
  - With no clock answer, the old host-only wait stays, and the message says so.
  - This matches tb's rule of review 336: a slow emulator counts as load, not against the image. It removes the 52 false address errors at load 90 to 110.
- **Clean-room.** All on the RE side: emulator harness, model diagnostics and tests. No stock behaviour, and nothing for the product side.

## Note
- **N1. The duc_fifo parser skips any line starting with "[".**
  - If the FPGA model ever answers a mark with a list such as "[1, 2]", that answer would be skipped. The check would then read a later line, or "", and fail.
  - That is the safe direction, and the model's answers are not lists today, so this is not a finding.
  - Matching the log line's own form ("[hh:mm:ss.fff] [LEVEL]") instead of a bare "[" would keep it exact.
