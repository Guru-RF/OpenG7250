# HIS gate review 488: tb/v1.1 18328506..c477c499

Verdict: **CLEARED**, no findings.
Cleared tb/v1.1 head: c477c499.

## Range
- 18328506 (cleared in 487) is an ancestor of origin/tb/v1.1 c477c499. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Eight files changed (+557 -19).
- Saved in .work/clean-room/r488/.
- **Units:** I ran the full discover on a detached checkout of c477c499, since removed: 2091 tests OK.

## Scans
- Diff token scan: no hits. Message scan: "adc".
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
Group B's second part also runs on the emulator (T-A3-02, -11, -12, -22, -24). The radio side and the model bodies are unchanged.
- **emu_sensors:** an injection's moment is its first hw.trace `adc_raw` read, the radio's own read, not the bench's send.
- **A cap** is judged as the commanded drive word lowered, or not raised. Watts stay the radio's to show.
- **Forward and reverse power** are set by sensor.set raw while keyed.
- **T-A3-11 and -12:** three drive-word claims each. T-A3-12 adds the filter case: a 2 s spike from 25 °C to 65 °C does not cap.
  - With the filter's time constant of 5 s, the filtered value reaches only about 38 °C, well under T2 (60 °C).
  - 65 °C held for five time constants caps. 57 °C, inside the hysteresis, holds the cap. 54 °C, below T2 minus the hysteresis, lifts it.
  - That is A3.4a's filter and hysteresis as the row needs.
- **T-A3-22:** decay is judged only where the cleared word was read within `t_blank` of the drive's fall. Otherwise it is a part with `no_pass`.
- **T-A3-02:** timed rows run from the word's first read to the action, and temperature rows from the bench's PaFilter estimate (named).
  - WARN, T4, PA current, sensor missing, RF while not keyed, L lowered while keyed and the ATU limit are parts with `no_pass`.
  - So the row cannot pass on the emulator until they close, which is honest.
- **T-A3-24:** the body is unchanged.
- **The emulator paths have not run yet** (hw.trace field names from emu's answers). Their first runs will show whether the names match. A mismatch shows as a part, not a pass, where a read is not found.

## Clean-room
Judging code. No stock behaviour.
