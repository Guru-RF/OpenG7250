# HIS gate review 246: fw/v2-m4 d0421b5a..3dc9ce64 (TX lock audit, docs only)

Requested by openg7250 on 2026-12-22. One commit, 3dc9ce64, pushed. It is the TX lock audit
re-check that spec's checklist (c2a0f6b0, review 245) opened.

## Range checks
- d0421b5a (the cleared fw/v2-m4 head, review 244) is an ancestor of 3dc9ce64. The range has
  one commit and no merges. origin/fw/v2-m4 is 3dc9ce64. Author and committer are on8st.
- One file changed, 20 lines in and 1 out: product/firmware/docs/tx-lock-audit.md. No code
  changed.
- rgate-test-3dc9ce64.log: 294 "test result: ok", FAILED 0, FULL-LINE-OK 2, ten RUN and ten
  CLIPPY-OK, "rgate: ended DONE code 0", ==COMMIT== 3dc9ce64. Slot A 228972, unchanged.
- Saved for the record: .work/clean-room/r246/fw.diff and msgs.txt.

## The change
Section 10 of the audit covers each path added since f7a89436: whether it can raise the
drive or key while TX is locked, its guard, where it sits, and its tests.

| Path | Audit says | Matches my review |
|---|---|---|
| Keyed-stall backstop (40c3ac76, 275a61e5) | atomics and a compare; on a trip, the mark, PB14 low only, the stop without pins | reviews 231 and 232 |
| NVIC read-back (423ab3e1) | reads only; a mismatch is a fault entry, which unkeys | review 240 |
| TIM7 keyer (78191b7b, d0421b5a) | keyer step and element output only; writes nothing outside emu-keys; active only while a source holds a key from try_key's permit; no pin, DAC, FPGA bus or key sequence | reviews 242 and 244 |
| First element whole (dd920ac1) | latched only inside a key attempt try_key began; cleared at landing, give-up, unkey, session end and a cancelled wait | review 234 |
| Hang from the last key-off (320e73f8) | changes when a held key ends; clamped; makes no key | review 223 |

DL1 (69daadda) and 0148 (c) (bd24f0e1) are noted as on no audited path. That is right: DL1
reads the bus only through section 7's permit, and reason 17 changes only DDC0's status.

I checked that the 16 long test and pin names cited in section 10 each exist as a function
at 3dc9ce64.

## The four checks
- **Traceability:** no hardware statement beyond cleared names (PB14, bias, DAC and SPI1 from
  HIS 85; TIM6 and TIM7 as reviewed).
- **Tags:** none claimed.
- **Indirect leaks:** none.
- **Safety under 0023 and 0025:** the audit closes the checklist's open line. None of the new
  paths makes a permit, calls key, or writes the drive, the bias or a T/R line. The backstop
  moves only PB14, and only low.

## Scans
- **Token scan of the added lines:** bias, PB14, DAC, latch, TIM6, TIM7, SPI1 and HIS 85. All
  are cleared names.
- **Commit-message scan:** PB14, TIM7, bias and latch.

## Verdict
CLEARED, no findings. The cleared fw/v2-m4 head is now 3dc9ce64.
