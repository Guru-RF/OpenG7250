# HIS gate review 341: tb/v1.1 3a643810..a9c61f87

Verdict: **CLEARED**, no findings. Two notes (N1, N2), not blocking.
Cleared tb/v1.1 head: a9c61f87.

The number 341 was kept for this review; 341b, spec's HackRF leakage instruction, was reviewed earlier.

## Range
- 3a643810 is an ancestor of origin/tb/v1.1 a9c61f87. There are two commits and no merges, and author and committer on both are on8st <258096273+on8st@users.noreply.github.com>:
  - e2c7d94a, T-A3-81;
  - a9c61f87, T-A3-76.
- Files changed: testbench/t_a3_81.py, testbench/t_emu_a3.py, unit/test_a3_81.py and the new unit/test_a3_76_hold.py (+130 -27).
- Saved in .work/clean-room/r341/.

## Scans
- Diff token scan: no hits. Message scan: no hits. stock, V1.0.1, V2.0.1, factory: 0.
- Six removed asserts, all in the unit tests. They are replaced by stricter ones:
  - any three keys span more than 10 s, over 8 keys;
  - a pure trip_wait_us test with its edges;
  - alive_if_due's edges;
  - (c)'s keys under 1 s apart.

  The sensor-call lists are shorter by design. The new unit file carries the MIT notice.

## e2c7d94a: T-A3-81
- **(b)'s pacing.** Each key now waits until TRIP_WINDOW_US (10 s, Table A3-2's SWR_REPEATED window) + 200 ms past the read of the trial before the previous one.
  - Every read comes at or after its trip, and every trip comes after its key. So trip n comes more than 10.2 s after the read of trial n−2, and that read comes after trip n−2.
  - So any three trips span more than 10 s, and no three fall within the window (A3.5).
  - The rate is 2 trips per 10.2 s, in place of a fixed 5.2 s after each read.
  - The trial counts are unchanged (spec 6bf91e4b). The random phase and the latest-time judging are unchanged.
- **alive_if_due.** sensors_alive now runs when 5 s of radio time have passed since the last call, measured on the trials' own read times, and on the first trial. It makes no extra fixture call. See N2.

## a9c61f87: T-A3-76
- **The hold.** Each retune is held keyed for t_rf_off + t_settle + 20 ms, in place of 100 ms:
  - 70 ms with the simulated 30 ms and 20 ms;
  - one more t_settle where the model's relays wait out their settle.

  This is A3.9a item 3's bound ("bounded by `t_rf_off` + `t_settle` from the edge") plus a 20 ms margin. The 1000 retunes, the ≥ 0.9 n band-change count and the order judging are unchanged, and the hold is noted in the result. See N1.

## Model
openg7250 reports:
- T-A3-76: U and S pass in 87 s, L a skip.
- T-A3-81: a skip in all three, since the model has no hw.trace. Its change runs only on emu-keys, not yet tried there.

I did not rerun these.

## Clean-room
Bench pacing only. There is no hardware fact and no stock behaviour. TRIP_WINDOW_US is Table A3-2's own figure.

## Notes
- **N1 (T-A3-76, a key cut short is not counted).** Each retune is judged on the unkey's order: RF off, t_rf_off, SEND released, then the relays. If a key has not reached SEND by the next unkey, that retune has no unkey order to judge, and nothing counts it as missing. The ≥ 0.9 n check counts band-relay moves, not completed keys.
  - The gap was there with 100 ms too, but 70 ms leaves only 20 ms past the spec's bound for the image's own key sequence, which runs over several passes.
  - Suggestion: count the retunes whose key reached SEND before the next unkey, and judge that count. A key past t_rf_off + t_settle + 20 ms is itself over A3.9a item 3's bound: a fail, or at least a part naming it. Then a slow image cannot thin out the judged set silently.
- **N2 (comment).** ALIVE_EVERY_US's comment says the calls are "no longer apart than (b)'s calls were (about 5.4 s)". With 2 trips per 10.2 s, (b)'s second trial falls within 5 s of the first and gets no call, so the calls can be about 10.2 s apart. The unit test shows exactly this (trial 3 after the 10 s window). That is harmless: tb's simulated P-SEN-2 detection time is 600 s (t_update.py), far above 10.2 s. But the comment should say "at most about 10.2 s apart, far below the 600 s detection time".
