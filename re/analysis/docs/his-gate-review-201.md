# HIS gate review 201: fw/v2-m4 dd75b1e3..ca81873b (EXTI15_10's entries and time on the load line)

Requested by openg7250, 2026-12-20. Range on origin, fetched. Cleared HIS base: his/next 4333c01a.

## Range

- dd75b1e3 is an ancestor of ca81873b; one commit, no merges, author and committer on8st.
- wakes.rs: a sixth slot, `Task::Exti`. Two handlers, `ExtiEnter` and `ExtiLeave`, are bound
  first and last to EXTI15_10 (net.rs). ExtiEnter stores the cycle counter. ExtiLeave adds the
  difference to a per-second sum and counts one entry. `roll()` turns the sum into microseconds
  with CORE_HZ. Neither handler touches a pending bit, a mask or an EXTI line, so DrdyHandler's
  first look at line 10 is unchanged. The only cost is a few cycles before DrdyHandler.
- flash.rs: `cycle_counter_on()` is now public, and main calls it once at boot after
  `telemetry::init()`. It enables the Cortex-M7 DWT counter, which is core architecture and not a
  board fact. It is idempotent, so the flash operations' own calls are unaffected.
- mgmt.rs: `LOADS = 6`; the arrays use it. The load line gains `wake_exti_ps` and
  `busy_exti_us_ps`. A const assert ties `TASKS` to `LOADS`, and net.rs's copy loop runs over
  `rates()`, so the two cannot drift.
- Guards: gate 172 C2 now requires the exact new binding text. wakes.rs names nothing of the chip
  bus (checked by the loop above it). The longest load line is about 1412 bytes, and its bound
  moves from 1400 to 1500, still under the 2048-byte ring.

## Hardware content

Nothing new. EXTI15_10, line 10 for DRDY and the CH394 INT# on the same vector were already in
the cleared binding and its comment. The 64 MHz in the comment is the HSI clock, which is already
CORE_HZ = HSI_HZ in console.rs. It is the chip's internal oscillator, not a crystal (D1 does not
apply). No stock sequence, value or timing appears. The run figures in the commit message (duc_iq,
ducproc, stkeyed, ticklim) come from the emulator's keyed 48 run on our own image.

## Scans

- Token scan: hits only on EXTI15_10, ExtiEnter, ExtiLeave, Exti and CH394, all names already
  cleared or public chip-vector names. No HIS-withheld items.
- Commit-message scan: EXTI, Exti and CH394 only, the same names.

## Test log

fw-m4's rgate-test-ca81873b.log:
- "test result: ok" x294, FAILED x0.
- FULL-LINE-OK x2, ten ==RUN== and ten CLIPPY-OK.
- "rgate: ended DONE code 0", ==COMMIT== ca81873b.

## Observations for the count

- O1: the load line is about 75 bytes longer. Review 194 O2, the console ring's fill at the
  flush, should be read with the new line in the image after the dd75b1e3 count.
- O2: "no behaviour change" holds apart from ExtiEnter's few cycles ahead of DrdyHandler. The
  DRDY gap figures from that image are not directly comparable with dd75b1e3's to the cycle.

## Verdict

CLEARED, no findings. Cleared fw head ca81873b.
