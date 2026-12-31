# HIS gate review 608: tb/v1.1 3675d631..55f14c16 (gate 605 N1 on the bench)

Verdict: **CLEARED**, no findings. This closes 605 N1's bench part.
- 605 N1's emu part (the bound sentence in CLOCKS-model.md) and its fw part (review 607, fw-m4 ab14a0d7) are separate.
- Review 607 stays reserved for fw-m4 ab14a0d7.

## Range
- 3675d631 is an ancestor of origin/tb/v1.1 55f14c16. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files:
  - testbench/testbench/core.py (+5);
  - testbench/testbench/time_base_n1.py (new, 74 lines);
  - testbench/unit/test_time_base_n1.py (new, 82 lines).
- +161, nothing removed. No bound or assert changed.
- Saved in .work/clean-room/r608/.

## Scans
- **Token hits:** PB14 (cleared HIS pin name, already used by T-A3-82) and the image's field names. No new hardware fact.
- stock and similar words: 0.
- No asserts removed.

## Units
- 2262 tests OK, on a detached worktree at 55f14c16. This matches openg7250's count.

## Content
- **core.run_one** adds the N1 note after the verdict.
  - It changes no verdict: the note is appended to ctx.notes only.
  - If it fails, it is caught, and that is noted too. It runs before clear_armed, so the existing end-of-test order is kept.
- **time_base_n1.note** adds a note on the emulator only (emu_sensors.on_emulator). It adds nothing for a row it does not name, and nothing on the radio.
- **ROWS** names the 14 rows that judge a span which may cross a WFI. Each names the virtual-time source it judges on: rf.log, net.log, hw.trace, key.log, cw.log, hw.observe t_us or hw.pcgap.
  - I checked three in source:
    - **T-B9-01** judges gaps on net.log's send stamps, with STAMP_TICKS slack on the emulator.
    - **T-B10-51** judges the first mark from cw.log, else key.log.
    - **T-A3-82** judges (f)'s tick gap from hw.pcgap at the limits-step address. step_tick_limits_us is information only, as the row says.
  - Emu's confirmation is that these stamps are the time source's elapsed time (NowUs), not the core-time path that 605 N1 is about. So N1's lag does not reach them.
- **LAG_NOTE** is the text for a future row that must judge on the image's clock. It keeps the bound and sends a verdict within the lag to me. Nothing uses it yet.
- **FW_N1_FIELDS and REPORTED** cover the T-EMU-BUSLOAD-48, -96 and -192 information rows.
  - They name hp_gap_max_us and wdg_gap_max_ms as the image's own figures: reported, not judged.
  - wdg_gap_max_ms is named as a lower bound on the radio. This matches my 31 Dec answer: no radio reading of it as refresh margin, and any future upper-bound row needs TIM6 or the emulator only.
  - None of the 14 rows reads any of the five N1 fields.

## Observation (not a note)
- Virtual-time stamps on the emulator have the time source's quantum granularity. Emu gives up to 20.8 us short within a quantum, in either direction at a span's ends.
- That is a different, earlier property from 605 N1. The rows with us-scale tolerances already carry their own slack (T-B9-01's STAMP_TICKS). Nothing to change here.

## Clean-room
Bench text in tb only. No stock behaviour, sequence or value. No emulator model detail beyond the bench-level log and command names already in use.
