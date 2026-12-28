# HIS gate review 511: tb/v1.1 9ad45f2a..045b43c3 (group B's bench side, lane d)

Verdict: **FINDINGS**, one (F1). The cleared tb/v1.1 head stays 9ad45f2a.

## Range
- 9ad45f2a (cleared in 507) is an ancestor of origin/tb/v1.1 045b43c3. Three commits (f6e6319c, 65214519, 045b43c3), no merges.
- Author and committer are on8st <258096273+on8st@users.noreply.github.com> on all three.
- Seven files changed (+203 -35).
- Saved in .work/clean-room/r511/.
- **Units:** I ran the full discover on a detached checkout of 045b43c3, since removed: 2129 tests OK.

## Scans
- Diff token scan: no hits. Message scan: "adc".
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none (the one line shown is a label's text).

## What is right
- **Keyed sessions on the emulator send EMU_DRIVE 255,** capped at the key (0085), so RF comes on and `while_keyed` words apply. That is emulator only.
- **I&Q from duc.feed** where the underrun had ended a key: T-A3-02's 1000 ms TX-time row, T-B11-16's phases, and T-A3-13 under the flood.
- **RF off by `rf_off_of`** (rf 0, else the FPGA TX enable, else the TX_STATE push, named) in T-B10-07, T-A3-02's UNKEY and fault rows, and T-A3-13. T-B10-07's earlier 531.5 ms had been `t_rf_off` late.
- **T-A3-13's injection moment** is the word's adc_raw entry. sensor.set replies `{}`, so the moment had been 0 and nothing was "before" it, which was a real bench fault, now fixed.
- **T-B10-51's PTT case and T-A3-19** no longer read the three hw.trace T/R lines as SEND (A3.6; my view of 28 Dec). No RF means no rf 1 and no nonzero drive word.
- **T-A3-44 on a guard build** judges moves only before `t_rf_off`. T-A3-11 names TX_STATE bit 2, LIMIT_STATUS bit 0, TLM_SWR and the words sent.

## Finding
- **F1. A reaction time over its bound becomes "not judged" with no upper limit.**
  - In t_m3_caps.py (T-A3-02's timed rows): `if at - due > max_ms * 1000: ctx.part("... not judged ... the image's sample of the word is not logged ...")`, with `no_pass`.
  - T-A3-13's "SWR above S2 under the flood" does the same: `at - t > 10_000` becomes a part.
  - The reason is real: the bound runs from the image's sample, which follows the word applied by up to the channel's sampling period, and that sample is not in hw.trace. But the part has no ceiling. An UNKEY 500 ms after the word, a firmware fault by any reading, would read "not judged", not fail.
  - `no_pass` stops a false pass, but the fault is hidden as a bench limit.
  - **It matters for the keying list.** Item 5 accepts T-A3-13 as complete when it reads skip with every check ok. With this part, a late SWR UNKEY under the flood would sit inside that skip.
  - **Fix:**
    - judge against the bound plus the channel's sampling period (P-SEN-2's read period for that sensor, from the set in force): over that is a **fail**;
    - only between the bound and the bound plus that period is a part, naming both figures;
    - the same for T-A3-13's 10 ms.
  - **Until it is in,** I read any such part in T-A3-13 or T-A3-02 on the keying set as blocking item 5, not as a bench limit.

## On openg7250's question about item (3), T-B10-32
- On 73a8d45a, T-B10-32 ends as a skip, with its A3.1a check OK (RF off 77.1 ms after the key, the settle's end, inside 75 to 85 ms). The only part is "the DUC gets zero samples while the FIFO is empty: the model's duc.fifo counts samples, not their values" (`no_pass`, model only).
- **Item (3) accepts that:** the A3.1a timing check passing, with that part named. B10.5's bound is the keying-relevant claim, and zero samples while empty is a reference-model property that the emulator cannot show and that carries no RF (no I&Q means zero samples).
- **The condition:** the skip carries no other part. In particular, none of F1's "over its bound, not judged" timing parts.

## Clean-room
Judging code. No stock behaviour.
