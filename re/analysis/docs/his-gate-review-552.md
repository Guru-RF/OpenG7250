# HIS gate review 552: tb/v1.1 550bfb90..2f55661f (never delivered, the console window)

Verdict: **CLEARED**, no findings, one note (N1). Cleared tb/v1.1 head: 2f55661f.

## Range
- 550bfb90 (cleared in 550) is an ancestor of origin/tb/v1.1 2f55661f. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+149 -4): t_0142.py, t_radio_bodies.py, t_rx_loss.py, and the units test_radio_bodies.py and test_rx_loss.py.
- Units: 2170 OK, run by the gate on a detached worktree at 2f55661f.
- Saved in .work/clean-room/r552/.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0. **Removed asserts:** none. The 4 removed lines are the moved row heads and the units that read the bodies' source.

## Content
- **`never_delivered`** names a sub-run with 0 DDC0 packets while the stream was asked for as "stream never delivered, not an ordinary loss". It gives rx_lost and rx_late as read, with the note that the firmware can lose edges uncounted in that state. It is information beside the sub-run's verdict, which already fails on 0 packets. It is used in every T-B6-09 sub-run and its keyed part, and in the unkeyed run of T-B10-56 and -57.
- **`ConsoleWindow`** wraps each of the three rows. It takes the console.log entries from the row's start, over every boot. In that window:
  - fw-m4's "dl1: cycle counter stopped" is quoted as information, with its first time and count per boot;
  - a "boot: reset cause watchdog" or "FAULT code 17" line is a fail, with its time and boot.

  Both strings match the firmware as it prints them: the boot stage's `boot: reset cause {}`, with `Cause::Watchdog` named "watchdog" in reset.rs, and fault.rs's `app: FAULT code {} (class {}) entered`. Lines before the row's start are not the row's, and with no console.log nothing is named.
- The row bodies moved unchanged to `b6_09_body`, `b10_56_body` and `b10_57_body`. The source-reading units follow them.

## Note
**N1. The window's check is skipped when the row raises.**
- `ConsoleWindow.__exit__` returns before reading the console when the body raised. A watchdog reset in the middle of a row is the likeliest cause of such an exception (lost connection, a timeout), and it is exactly what the window is there to name.
- The row then ends in error, not a pass, so there is no false pass. But the reset goes unnamed.
- When next touched, read the window and record the check on an exception too, except Skip or Blocked raised before the row started anything. Then let the exception go on.

## Clean-room
Test code on our own firmware's console output, run on the emulator. No stock behaviour.
