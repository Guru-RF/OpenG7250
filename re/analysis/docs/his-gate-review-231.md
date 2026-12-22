# HIS gate review 231: fw/v2-m4 b6fb91b3..40c3ac76 (KH1 backstop)

Requested by openg7250 on 2026-12-22. One commit, 40c3ac76, pushed. It builds A3.6 "Stall
while keyed" (0147 (b), spec d9f99571, review 226) on option (4), with review 227's N1 and
review 226's N2.

## Range checks
- b6fb91b3 is an ancestor of 40c3ac76. The range has one commit and no merges.
  origin/fw/v2-m4 is 40c3ac76. Author and committer are on8st.
- 13 files changed, 313 lines in and 13 out.
- rgate-test-40c3ac76.log: 294 "test result: ok", FAILED 0, FULL-LINE-OK 2, ten RUN and ten
  CLIPPY-OK, "rgate: ended DONE code 0", ==COMMIT== 40c3ac76. Slot A 226604 (86.4 %), slot B
  226636.
- Saved for the record: .work/clean-room/r231/fw.diff and msgs.txt.

## Against the conditions I set (KH1 views, reviews 226 and 227)

| Condition | In 40c3ac76 | Met |
|---|---|---|
| Off the net task, no lock the net tasks hold | backstop::check on tx_path (safety executor); the stamps are Relaxed atomics, written in p2.rs | yes |
| PB14 low only, no FPGA write, no SEND, no relay or chain A move | safe::bias_safe_now drives keyseq::bias_safe_writes, which is FACTS.dac_reset (PB14) and nothing else; no bus call | yes |
| Option (4): log, then reset on the unexpected-stop path | stop_keyed_stall calls stop_with(KEYED_STALL_STOP, false) | yes |
| One shared stop function, only apply_at_reset behind the flag | stop and stop_keyed_stall both call stop_with; the flag gates apply_at_reset alone | yes |
| N2: no LD after PB14 low | pa_dac write_word reads STALLED and pulses LD in one critical section; check() sets STALLED in a critical section before PB14 low | yes |
| The start raises INTERNAL_ERROR keyed-stall; a lost log errs to WDT_RESET_AT_START | main.rs stopped_keyed_stall checks the entry before this run's "start after" | yes |
| 227 N1: no embassy per-byte transfer left on SPI6 | Operation::Transfer goes lean up to LEAN_MAX, longer is refused; pinned | yes |
| Host tests | crates/safety backstop.rs: both triggers, only while keyed, the 32-bit wrap, the margin against the watchdog | yes |

No new hardware statement. PB14 and VrefL are cited to HIS 85 "RESET and RF out (KH1)"
(his/next 458f9882) as "not shown to be RF off". No stock item.

## Finding
- **F1 (important): the backstop acts up to about 6 ms past 0147's bound.**
  - backstop::check runs only on tx_path's tick, txpath::PERIOD_MS = 5 ms.
  - g7250_safety::backstop::stalled fires only when now − stamp > 20 ms (or > KEYED_TIMEOUT +
    20), on a 1 ms clock.
  - So after the last limits' tick at time L, PB14 goes low at the first 5 ms tick past
    L + 20 ms, which can be as late as L + 26 ms. The same holds for the HP trigger after
    KEYED_TIMEOUT + 20 ms.
  - Spec A3.6 (d9f99571) says the backstop "MUST act when ... the limits' safety tick ... has
    not run for 20 ms". T-A3-82 (a) judges "PB14 low no later than S + 20 ms and no later than
    KEYED_TIMEOUT + 20 ms after the last packet acted on before S". On the emulator, T-A3-82
    (a) would fail for many stall phases.
  - The safety cost is small (a few ms against the watchdog's 2 s), but it is a safety MUST
    with a timed test.

  **Fix, either way:**
  - (i) check the backstop on its own 1 ms Ticker on the safety executor; or
  - (ii) trip at 20 ms minus the check period and the clock's 1 ms, so the action always
    lands by 20 ms.
  
  With either fix, add a host test that steps the stamp phase across the check grid and
  asserts the action by the bound, and say the latency in the code. If (ii) changes the
  trigger thresholds, the spec text "has not run for 20 ms" still holds as a bound.

## Note (not a finding)
- **N1:** the stamp keyed is key.keyed().is_some(), which turns true when the key path's
  source is set at the end of the key sequence. It is stamped after the packet and after
  tick_key.
  - A stall inside tick_key, after the RF step and before the stamp, would leave KEYED false.
    That window is a few instructions.
  - Stamping keyed_or_keying() instead closes the window at no cost. The backstop acting
    during the key sequence's relay settle is harmless, because it moves nothing but PB14.
  - Take it with F1's fix.

## Verdict
FINDINGS: one, F1. The fw/v2-m4 head stays at b6fb91b3 until a fix commit is reviewed.
Everything else in 40c3ac76 meets the conditions, so the fix review only needs to cover F1
(and N1, if taken). The emulator evidence (T-A3-82 with emu's stall fixture) comes after the
fix.
