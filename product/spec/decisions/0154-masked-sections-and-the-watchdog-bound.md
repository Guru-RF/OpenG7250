# 0154 — Masked sections, and the watchdog as the bound for a masked hang while keyed

- Status: accepted (ON8ST, 2026-12-28, (a), relayed by the openg7250 session). Drafted on
  2026-12-27 by this session from the gate's question on a 273 µs masked section in the console's
  pump, with fw-m4's figures and [HIS] HIS-13 (his/next ca9bb856); gate review 483 N1.
- Date: 2026-12-28
- Builds on: A3.6 "Stall while keyed" (0147), A3.10 and DL1, B2.3 "Flash work" (0055 point 3),
  B6.7 (rates offered without loss), Table A3-2.
- Question for ON8ST: should the spec bound how long the firmware may mask configurable
  interrupts, and accept the independent watchdog as the only bound for a hang inside a masked
  section while keyed?

Applied (2026-12-28, at acceptance): A3.10, after DL1's paragraph (the rule and the watchdog
bound); `spec/CHANGELOG.md` "Decisions:"; the header's Status line.

## Context

No text bounded a masked section. A3.6's keyed-stall backstop runs on its own timer interrupt
on a time base that handling cannot hold off, and acts within 20 ms; A3.10 asks that load not
delay an unkey; DL1 sheds sample-ready edges past a budget. A section with configurable interrupts
masked (PRIMASK) holds off all of them: the sample-ready service, the safety tick, the keyer and
the backstop's own timer. The gate found a 273 µs masked section in the console's pump, which made
a late sample-ready service. After fw-m4's fix (fw/v2-m1 73a8d45a: the pump takes one byte per
masked section) the longest masked section outside flash work is
the time driver's queue walk, about 5 to 10 µs (3 to 6 µs on the emulator); the tightest
consumer is the sample-ready grid, 20.8 µs at 192 ksps, not a safety reaction.

A hang inside a masked section is ended only by the independent watchdog (IWDG): 64000 LSI
periods, 2 s nominal, 2.177 s at the LSI's slowest 29.4 kHz (the LSI 29.4 to 33.6 kHz over the
MCU's temperature and supply range, nothing trims it, the watchdog cannot be stopped once
running: [HIS] HIS-13). It is refreshed only by the thread-mode watchdog task every 250 ms after
the safe-state check, and by the flash routines while masked, never keyed (fw-m4). That is far
over A3.6's 20 ms and every other keyed bound.

## Options

- (a) A MUST on masked sections (outside flash work shorter than one sample-ready period; no
  unbounded loop or peripheral wait; no SPI transfer masked), and the watchdog's 2.177 s accepted
  and stated openly as the last-resort bound for a masked hang while keyed.
- (b) The same MUST, and a further bound for a masked hang (for example a shorter watchdog
  period while keyed, or a check outside the core); costs a hardware or firmware change and a
  HIS answer.
- (c) No rule; masked sections left to the firmware's care.

## Decision ((a); accepted)

A3.10: a section in which the firmware masks configurable interrupts MUST, outside flash work, be
shorter than one sample-ready period at the rate in force (20.8 µs at 192 ksps, longer at the
slower rates); it holds no loop without a fixed bound and no wait on a peripheral, and no SPI
transfer runs masked. During flash work the erase or program may stay masked (B2.3; 0055 point 3).
A hang inside a masked section while keyed is bounded by the independent watchdog, 2 s nominal and
2.177 s worst case ([HIS] HIS-13), not by A3.6's 20 ms; this is the last resort, and the rule
itself keeps masked sections short.

## Consequences

- The firmware's masked sections are judged against the rule (fw-m4's list after the console
  fix); a new masked section needs its length known at build.
- A3.6's 20 ms bound covers a stall with interrupts enabled; a masked hang while keyed can hold
  RF up to about 2.177 s, accepted as the last resort.

## Sources

- Spec A3.6 "Stall while keyed", A3.10, B2.3 "Flash work", B6.7, Table A3-2; decisions 0055,
  0147, 0149; [HIS] HIS-13 (his/next ca9bb856); fw-m4's figures and the gate's question, relayed by
  the openg7250 session on 2026-12-27 and 2026-12-28; gate review 483 N1.
