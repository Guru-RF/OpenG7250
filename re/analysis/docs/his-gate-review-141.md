# HIS gate review 141: emu/bench 0c3fff91..cefa4971

Date: 2026-12-15. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The range starts at the cleared head emu/bench 0c3fff91 (review 132), so there is no gap. It is
one commit with no merge, by on8st, and the start is an ancestor of the end. All 10 files are under
re/emu (+142 -6). On origin, emu/bench = cefa4971.

### emu cefa4971: bus.load

- New fixture bus.load, {action: start|read}. read answers {t_us, window_us, net_bus_busy_us,
  share}: the time the network chip's bus carried frames since start, as the emulator's bus timing
  charges it, over the radio-time window.
- It is refused without the emulator's bus timing (G7250_SPI6_TIMED=1), rather than report an idle
  bus.
- G7250Spi.cs exposes the timing, and G7250BenchAgent.cs computes the share.
- Checked by bus_load_check, in m1_smoke. openg7250 reports smoke p29 ALL PASS, 95 ok.

## Review 138 N1, emu half: closed

The bench-facing field is net_bus_busy_us, as asked. tb already reads that name (review 139).
**N1 is closed.**

Observation, not a finding: FIXTURES.md's bus.load entry still names SPI6, in the refusal text
"(G7250_SPI6_TIMED=1 needed)" and in the Limit line. That is the runner's own switch name, on the
RE side, and SPI6 is a cleared HIS fact (HIS 40), so it is no leak. tb at 3e716694 has 0 mentions
of SPI6 and should not copy the refusal text into its own wording.

## Watch item (from review 138)

- bus.load now has a documented, cleared form (this review). That half is done.
- Decision 0142 is still not in spec/draft (bca3978f on origin). The T-EMU-BUSLOAD rows remain
  information only until 0142 arrives and is reviewed.

## Checks

- Every file is under re/emu. Emulator behaviour stays out of the HIS. No HIS statement changes.
- Token scan (r67/scan.py) hits:
  - SPI6 in the emulator model, harness and check, all RE side;
  - the log ring address in the check's environment, which is an existing emulator setting.

## Verdict

CLEARED, no findings. Review 138 N1 is closed. The cleared head is now emu/bench cefa4971. Open:
the watch item for 0142.
