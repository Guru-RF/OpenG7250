# HIS gate review 620: re/emu b915a855..e0851993 (on origin, a missed range)

Range: 14 commits on emu, reviewed from my last cleared emu head b915a855
(review 444). They went to origin without a gate review.

Review 605 started at e0851993. That was the base given with the bundle,
and I did not check it against my last cleared emu head. That is my
slip, and it is recorded in HANDOVER. 605, 611, 612, 614 and 615 cover
e0851993..b54aa164.

Verdict: **CLEARED, with one finding (F1) open on hw.pcgap's keyed mode.**
cpu.timebase, adc.stall, cpu.stall's duty form and the other changes
clear. Until F1 is fixed, a keyed hw.pcgap reading cannot pass a keyed
gap bound. It can still show a failure (a gap over the bound).

## Commits

| Commit | Change |
|---|---|
| a235dab7 | ADC model keeps the bench's sensor words over an MCU reset |
| 0a837e2c | cpu.stall duty form (gate item 8) |
| 5c22f0fc | IRQ probe samples PRIMASK, BASEPRI and NVIC ISPR1; CH394 socket diag |
| 79bb00d1 | sensor.set while_keyed follows the CW element word |
| 0bbc4ba4 | T-EMU-93 tolerance 0.05; FIXTURES.md text |
| c9acccf9 | Timer and CYCCNT reads at the core's own time |
| 87403aad | cpu.timebase |
| 007653f9 | The sync-point fixes after the smoke |
| 83eb9c4a | adc.stall |
| 437475da | T-EMU-94 |
| 855e785e | hw.pcgap |
| 524d11d4 | T-EMU-94 and T-EMU-95 fixes |
| 46fec538 | Core time after an idle wait |
| e0851993 | T-EMU-96's Fu |

The core-time model these commits build (c9acccf9, 007653f9, 46fec538)
was replaced by 22a6b71e, one sync point per machine, which review 605
cleared. I did not review the intermediate forms again.

## Checks made here

- Range: ancestor ok, 0 merges, author and committer on8st, 0 stock
  words, no removed asserts.
  - All 20 files are under re/emu. No product-side file is touched.
  - The message and diff hits are emulator-side names: timers, ADC,
    EXTI, CH394, and the stub address 0x0FFF0C00 in emulator stub
    memory. They stay in re/emu.
- **cpu.timebase** (G7250Dwt.cs at e0851993):
  - From at_us, CYCCNT holds the count of at_us. The first access after
    at_us folds the counted cycles up to at_us, and CYCCNTENA reads 0.
  - The image's own bit is kept. A CYCCNT write while stopped sets the
    held count.
  - Clear restarts counting from now. keep_over_reset survives Reset(),
    and a power-on drops it.

  The code matches FIXTURES.md.
- **adc.stall**: a held conversion leaves ADSTART set and sets neither
  EOC nor EOS, and gives no interrupt or DMA request. ADSTP and ADDIS
  end it as on the chip, and once and sticky arms behave as documented.
  The signal names are sensor.raw's existing ones.
- **cpu.stall duty form**: a hook at the handler's first instruction
  sends the PC to a stub, and a bus-write release ends each hold on time.
  The documented limits (a stacked frame names the stub; a late first
  entry shortens the share) are stated. It is kept out of counted timing
  rows except the duty run itself.
- **CH394 change**: diagnostics only (fsr_read, tx_data). No behaviour
  changes.
- **Sensor words kept over an MCU reset**: this is right, because the
  sensor inputs are physical and an MCU reset does not change them.
- **Runner self-checks**: T-EMU-93 to -96 passed in hds32 at b54aa164
  (76 pass, 0 fail, 3 skip).

## F1 (important): hw.pcgap's keyed mode drops the gaps at the key and at the unkey

`PcGapHit` counts a gap only when both of its ends came while `RfOn()`:
`if(!pgKeyed || (k && pgLastKeyed))`. The code is the same at b54aa164.
A gap that starts while keyed and ends after RF went off is not counted.
The same holds for a gap that starts before the key and ends keyed.
These are the two gaps a limits stall produces when it ends in an unkey
(keyed timeout, backstop, SWR), and the delay to the first limits step
after the key.

Failure scenario:
- T-A3-82 (f), or D1, arms hw.pcgap keyed on limits_step.
- The image stops reaching limits_step for 25 ms while keyed, and the
  backstop or the keyed timeout turns RF off.
- The next hit comes with RF off, so the 25 ms gap is discarded.
- `longest_gap_us` shows only the short keyed gaps before it, and the
  8 ms point passes.

Fix: count every gap whose start or end was keyed, or better the keyed
part of the gap, from max(last hit, RF on) to min(hit, RF off). Then
record `longest_keyed` with both times. Show an A/B that fails on the
old code: a test image that skips the hooked address for more than 8 ms
up to an unkey must give a counted gap over 8 ms with the fix, and none
without it.

Until the fix, hw.pcgap's keyed result is a lower bound. It can show a
gap over 8 ms (a fail), but it cannot confirm that no keyed gap exceeded
8 ms. That covers T-A3-82 (f) and D1's keyed gaps.

## Notes (no finding)

N1. `Reset()` sets DWT_CTRL and CYCCNT back at every MCU reset. On
ARMv7-M the DWT is reset only by a power-on (cold) reset, not by a system
reset. The behaviour is older than this range. cpu.timebase's
keep_over_reset true is the case that matches a debugger's set-up
persisting over a system reset, so T-A3-83's over-reset part should use
it. Name the reset difference in CLOCKS-model.md as an emulator
assumption.

N2. `RfOn()` includes the CW element gate. So in a CW keyed run, hw.pcgap
keyed counts only within elements, and gaps spanning an element gap are
dropped. F1's fix should take RF on as key 1 with the bias on, or say
which definition a row uses.

N3. Process: an emulator push names the last cleared emu head and the
reviews that cover the range to it, so a base like 605's is checked
against that head. I now check it myself at every emu review.

Cleared emu head: b54aa164 (on origin, with F1 open on hw.pcgap's keyed
mode).
