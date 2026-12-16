# HIS gate review 162: tb/v1.1 5cbeb8ce..800c90ef, fw/v2-m4 2e580c78..afaac685

Date: 2026-12-16. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Ranges and gaps

| Range | Start cleared in | Commits | Merges | Files outside product/spec | On origin |
|---|---|---|---|---|---|
| tb/v1.1 5cbeb8ce..800c90ef | review 161 | 4 | 0 | 9 (+505 -23) | 800c90ef |
| fw/v2-m4 2e580c78..afaac685 | review 161 | 1 | 0 | 6 (+231 -11) | afaac685 |

In both ranges the start is an ancestor of the end, and all commits are by on8st.

Spec imports:

- tb: `git diff a98479a8 800c90ef -- product/spec` is empty. b90fa3f6 imports spec/draft a98479a8,
  cleared in review 161.
- fw: product/spec is unchanged in the range.

## tb b90fa3f6, c04625db, b0cd3c85, 800c90ef

- **b90fa3f6:** the spec a98479a8 import and the catalogue rebuilt.
- **c04625db:** the reference model follows 0144.
  - While armed or keyed, a new DDC0 set-up (the rate from the DDC-specific packet, and the phase
    word from High Priority) is held, with reason 16, until the safe state.
  - Only the newest is held. A rate that is not offered is refused with 3, not held.
  - STREAM_STATUS is pushed on change.
  - Tests are in refmodel/tests/rfpath.rs.
- **b0cd3c85:** T-B6-29.
  - A rate change and a retune while armed give reason 16 and no packet. After the disarm the
    stream resumes at the newest set-up, with a skip.
  - The samples of the new rate are judged with rx.signal's counter where it is offered. The new
    frequency itself is not visible on the emulator, and the test says so.
  - Owner.setup sends DDC0's rate before the arm, for the set-up of T-B10-55.
- **800c90ef:** a fix to T-B5-26, cleared in review 161. The burst is placed on one absolute radio
  clock: hw.observe t_us where offered, else the host's monotonic clock. Before, it used a fresh
  RadioClock, so the burst lead was the radio's whole uptime.
- Checks:
  - Bench-interface terms only. The model's fields are P2 protocol fields: DDC-specific bytes
    18–19 and the High Priority DDC0 phase word. These are not FPGA frame fields.
  - The model says nothing about the 0x01 frame, which matches the gate note at 8bab8bfd.
  - Fixtures: hw.observe and rx.signal (kind counter or off, alone). Both match the cleared
    FIXTURES at emu/bench eaf2e287, and tb already uses rx.signal (t_b5_more.py).
  - Scan hits are TX_ARM 0x0201 and TX_ARM_STATE 0x0202, management ids as in review 161. A 32-bit
    wrap mask on sequence numbers and a frequency in a note are not hardware.
  - No message hits.

## fw afaac685: long passes on the console

- The load line gains step_slot_us (the DDC0 slot, frame write included) and step_catchup_us (one
  part of the record catch-up). STEPS is now 15.
- mgmt::LongPass sums each step's time within a pass. A pass over LONG_PASS_US (10 ms) that is the
  longest so far gives one console line, "net: long pass <busy|tail|general> N us: ...".
- The load line's length limit in tests is now under 1200 bytes (1116 at worst) of the 2048-byte
  ring.
- The basis is emu's prove55 run of our own image 1c2f46b2: busy_pass_max_us 53393 and
  wdg_gap_max_ms 339.
- Checks:
  - Diagnostics only. Every figure is fw's own or an emulator measurement of our image.
  - No pin, register or stock behaviour appears. The frame write is timed, not changed.
  - Safety under 0023 and 0025: not touched.
- Full line, repo g7250-fw-m4, file .work/logs/rgate-test-afaac685.log: test result: ok ×285,
  FAILED 0, FULL-LINE-OK, rgate: ended DONE code 0, ==COMMIT== afaac685 and the rgate-job id
  match.
- Observation, not a finding: wdg_gap_max_ms 339 in the keyed span is well inside fw's own
  wdg::TIMEOUT_MS 2000. The new line is there to find the cause, and that is fw-m4's work.

## Token scan

- fw: no hits in the diff or the message.
- tb: the hits above, all explained. No message hits.

## Verdict

CLEARED per range, no findings:

- tb/v1.1 800c90ef
- fw/v2-m4 afaac685

Open: the images of afaac685 when they come.
