# HIS gate review 242: fw/v2-m4 423ab3e1..78191b7b (CW keyer on TIM7)

Requested by openg7250 on 2026-12-22. One commit, 78191b7b, pushed. It builds the CW keyer on
a TIM7 one-shot interrupt at priority 2, my (B) view of the same day. It touches keypath.rs
and cw.rs, which are fw-m3's files, under openg7250's coordination.

## Range checks
- 423ab3e1 (the cleared fw/v2-m4 head, review 240) is an ancestor of 78191b7b. The range has
  one commit and no merges. origin/fw/v2-m4 is 78191b7b. Author and committer are on8st.
- Eight files changed, 591 lines in and 36 out: board/app/src cw_timer.rs (new) and main.rs;
  crates/safety backstop.rs, cw.rs, cw_timer.rs (new), keypath.rs and lib.rs; forbidden.rs.
- rgate-test-78191b7b.log: 294 "test result: ok", FAILED 0, FULL-LINE-OK 2, ten RUN and ten
  CLIPPY-OK, "rgate: ended DONE code 0", ==COMMIT== 78191b7b. Slot A 229292 (87.5 %), slot B
  229292.
- Saved for the record: .work/clean-room/r242/fw.diff and msgs.txt.

## Against the six items of the (B) view

| Item | In 78191b7b | Met |
|---|---|---|
| (1) ISR bounded | on_tick: the flag clear, a snapshot under the lock, one cw_timer::step, a commit under the lock, then one reload program; the wait is clamped to 1..65 000 us; no loop | yes |
| (2) Unkeys and faults win in every order | commit() writes only if the snapshot's generation still matches and the state is active; force_off bumps the generation, clears active and out, and drives the output off under the lock; the board's unkey calls force_off before RF off; a host test puts an unkey between the read and the write | yes |
| (3) Critical sections copy-only and measured | four interrupt::free sections (sync, force_off, the snapshot, the commit); the ELF figures in the commit are 49 and 50 instructions, and 38 plus a 56-byte copy, about 2 us at most | yes |
| (4) NVIC layout read back | irq_priority_byte expects TIM6 0, TIM7 2, CEC 6 and the rest 1, at every roll (host test); TIM7 has no other user (pin) | yes |
| (5) One clock | the ISR steps on crate::now(), KeyPath's clock; the mark's end is on it; a host test runs a 900 ms dash through 65 ms wakes, with the hang from the mark's end | yes |
| (6) No FPGA bus or DUC lock in the ISR | the output is emu_keys::element only, and in a release build nothing; pinned | yes |

My earlier terms also hold. The ISR steps the keyer and drives the element output only. Key,
unkey, the 1 s cap and the hang stay with KeyPath. The output is on only while active, that
is, while KeyPath's source is set.

## The four checks
- **Traceability:** no new hardware statement. TIM7, RCC and its 64 MHz clock (PSC 63, so
  1 us), and the NVIC are public RM0468 and Arm facts and the project's clock. DAC, SPI6,
  Ch394, spi1 and latch occur in context lines and comments already cleared.
- **Tags:** none claimed.
- **Indirect leaks:** none.
- **Safety under 0023 and 0025:** the keyer interrupt sits below DRDY and the backstop. It
  can only drive the element output, and every unkey turns that output off first.
- **Flash:** 87.5 % with about 1.4 KB left below 88 %. That is over the 1 KB rule, and the
  commit records openg7250's exception with its breakdown.

## Scans
- **Token scan of the added lines:** TIM7, TIM6, RCC, MHz, EXTI, DAC, SPI6, Ch394, spi1 and
  latch, as above.
- **Commit-message scan:** the same names.

## Note (not a finding)
- **N1:** when KeyPath's sync passes active = false, it resets the keyer but leaves the
  shared `out` set until force_off. Today force_off always follows, in the board's unkey,
  because the only way to clear the source is the unkey. If another path ever clears the
  source, have sync turn the output off too. The cost is one compare.

## Open
- **Emulator evidence on the next image set (emu's TIM7 model, f8d93297):** T-B10-43 to -46
  mark and space error, and tx_path's reaction rows unchanged.

## Verdict
CLEARED, no findings. The cleared fw/v2-m4 head is now 78191b7b.
