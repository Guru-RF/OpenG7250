# HIS gate review 579: tb/v1.1 d03a37bc..783cfbd8 (the keyed timeout's reason and reference; 574 F1)

Verdict: **FINDINGS**, one finding, one note. 574 F1 is mostly closed; F1 below is what remains of it. Cleared tb/v1.1 head stays fd361478.

## Range
- d03a37bc is an ancestor of origin/tb/v1.1 783cfbd8. Two commits (0de8ebd7, 783cfbd8), no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+280 -78): t_a3_81.py, t_a3_82.py, t_emu_a3.py, t_m3_caps.py and two unit files.
- Units: 2225 OK, run by the gate on a detached worktree at 783cfbd8.
- Saved in .work/clean-room/r579/.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- **Removed asserts:** source-reading and unit asserts replaced with the new forms. swr_row_active now returns 'active', 'part' or 'fail'. The tx_path-first order is still pinned. None is weakened.

## 0de8ebd7: my keyed-timeout adds
- **The stretch after the last HP packet.** It reads the socket for KT + 0.2 s with no packet sent, while the DUC I&Q goes on. TX_STATE is then read.
- **Reason 2 only.** The keyed timeout is judged only on unkey reason 2. Any other reason fails the row's setup, named.
- **Reason 3 has its own point** (underrun_point): RF off by KT + 10 ms after the underflow's start. The start is net.log's send of the first status packet with byte 30 bit [2], else a part. P-TIM-2 is pending, so only the upper side is judged, and the commit says so.
- **The reference, both ways.** key.log's last HP datagram taken is shown beside net.log's last send, and `a3_82_kt_ref=keylog` switches to it. The default is net.
- **tb's HP packets are unnumbered** (seq 0, B11.6a's unnumbered mode), so none is dropped as stale.

## 783cfbd8: 574 F1
- The only parts left are (1) no S2 in force, (3) a forward word tb sent at or under P_min, and the callers' own (tx_path not taken in (f), the probe's key not confirmed in T-A3-81).
- With tb's set in force and keyed, these are fails, "the image fails open":
  - (2) SENSOR_VALID showing forward or reverse invalid;
  - (3) TLM_SWR 0 with both valid and forward above P_min.
- **The exception.** FAULT_CODE 9 with TX_STATE unkeyed is judged as Table A3-2's reaction, with the next key refused (a new PTT edge, TX_STATE bit 0 clear after it). Its 10 ms is timed by the coming adc.stall row.
- All three rows go through swr_outcome: (f), T-A3-81 (b) and (c), and T-A3-72. A rerun of f82g on 040ac513 would now fail (f).

## F1: a 'part' condition still hides a failed reading
- swr_row_active returns `"part" if part else "fail" if fail else "active"`. So when a part condition and a failed reading occur together, the row is a part. Examples: LIMIT_SWR 0, or a forward word at or under P_min, beside SENSOR_VALID showing a power invalid.
- A failed reading keyed with the set in force is the image failing open whatever S2 or the forward word are. Spec 604f2bc3's paragraph makes every row whose input cannot be read act as tripped, not only SWR, and a lost S2 can itself come from the same calibration handling.
- **Fix.** (2) takes precedence over the parts: SENSOR_VALID invalid is 'fail' whatever else holds. Keep (3)'s TLM_SWR test as it is, since it already applies only with forward above P_min and both valid. Add a unit with LIMIT_SWR 0 beside SENSOR_VALID 0b01 giving 'fail'.

## N1: the reaction's reason and id
- swr_outcome accepts FAULT_CODE 9 with an unkey, whatever TX_STATE's reason. Since spec 604f2bc3 (cleared, 577) and 2205d4bd (578), a failed reader unkeys with reason 4 and limit id 9 (LIMIT_SENSOR), whichever unkeys first.
- When tb takes in 2205d4bd, add that TX_STATE check to the exception: reason 4, id 9, LIMIT_STATUS bit 16 + 9. A firmware that enters the fault without the limit trip should not pass these rows.

## Clean-room
Test code on our own firmware, run on the emulator. No stock behaviour.
