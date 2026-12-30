# HIS gate review 585: tb/v1.1 783cfbd8..533338e6 (six commits: T-A3-85, 579 F1, spec 0d64b832 imported)

Verdict: **FINDINGS**, one finding. 579 F1 is closed. Cleared tb/v1.1 head stays fd361478.

## Range
- 783cfbd8 is an ancestor of origin/tb/v1.1 533338e6. Six commits (64cf1a0b, 3f8af48e, a81c6eec, e411704c, 1fd7bdc5, 533338e6), no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+599 -17): the spec import (three files), catalogue (build.py, json, md), __main__.py, t_a3_82.py, t_a3_85.py (new), t_m3_caps.py and two unit files.
- Units: 2240 OK, run by the gate on a detached worktree at 533338e6.
- Saved in .work/clean-room/r585/.

## Scans
- Diff token scan: the catalogue's sha256 line only. Message scan: "adc" (the fixture) and "register" (the register map).
- stock, V1.0.1, V2.0.1, factory: 0. **Removed asserts:** none.
- **The spec import is byte-equal to spec/draft 0d64b832.** I checked network-interface.md, CHANGELOG.md and register-map.yaml by SHA-256, and all three are equal.

## Content
- **579 F1, closed (a81c6eec).** swr_row_active tests (2) first. SENSOR_VALID showing forward or reverse invalid, or not read, is 'fail' whatever LIMIT_SWR or the forward word. (3)'s TLM_SWR test is as before: a part beside (1). Units cover LIMIT_SWR 0 with 0b01, a low forward word with 0b10, both, and not read: each 'fail'.
- **The tick gap (3f8af48e, corrected by e411704c).** step_tick_limits_us is the longest single tick_limits call, not the gap, as fw-m4 said, so it is now information. My 8 ms gap is a part until a gap measure exists (fw-m4's 4aad56c4, or emu's probe). Right.
- **T-A3-85 (533338e6, from 64cf1a0b).** Each cycle runs keyed with PTT, CW select clear, HP every 10 ms and DUC I&Q at 192 kS/s, with adc.stall {signal forward, keyed true} at a random phase, 100 cycles, each ended by a RESTART.
  - **(a)** is tallied: the hold seen; RF off within 10 ms flat as the FPGA write, else the first RF-off state, named; SEND after RF gone and T/R back; the next PTT edge not keying.
  - **(b)** on the first cycle: the fault, the class, the drop reason 6, the arm refused, FAULT_CLEAR NOT_CLEARABLE, and with the hold kept also fault_9 +1 and the console line.
  - **(c)** after each RESTART: FAULT_CODE 0 and keying again. "With the hold in place at the start" is a part, because adc.stall drops its hold at an MCU reset. That is honest; it becomes judgeable if emu adds keep_over_reset.
  - It is blocked without adc.stall, and registered under its spec id.

## F1: the unkey rule accepts SENSOR_IMPLAUSIBLE's reason 5 alone
- t_a3_85.unkey_by passes reason 4 with id 9 and LIMIT_STATUS bit 25, **or reason 5** (the fault) with no id or bit. The same weaker rule stands in t_m3_caps.swr_outcome's exception (fault 9 with any unkey), which I named in 579 N1.
- spec's words, imported here byte-equal, require the trip's mark whichever comes first:
  - T-A3-85 (a): "the unkey reads TX_STATE unkey reason 4 with limit id 9 LIMIT_SENSOR and LIMIT_STATUS bit 16 + 9 set, whichever unkeys first, this rule's trip ... or the plausibility row's SENSOR_IMPLAUSIBLE";
  - T-A3-84 (a), after 2205d4bd, says the same.

  As I said in review 578, when both act in the same tick the firmware records the trip's unkey before it enters the fault, and fw-m4's C does that. "Whichever first" means the order does not change what is required.
- **Failure:** a firmware that raises SENSOR_IMPLAUSIBLE but never trips the row (no reason 4, no LIMIT_SENSOR bit) passes T-A3-85 and the SWR rows. The paragraph above Table A3-2 is then untested by these rows, although it is the fail-closed rule for every unreadable input.
- **Fix.**
  - In unkey_by, require reason 4 with id 9 and bit 25.
  - Make reason 5 a fail, named "the fault without the limit trip".
  - Require the same in swr_outcome's exception, with LIMIT_STATUS read beside TX_STATE.
  - Add units for reason 5 alone failing, and for reason 4 with id 9 but without the bit failing.

## Clean-room
Test code on our own firmware, run on the emulator, and spec text imported byte-equal. No stock behaviour.
