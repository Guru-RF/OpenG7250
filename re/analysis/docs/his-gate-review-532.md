# HIS gate review 532: fw/v2-m4 62b1964f..e7793681 (with 531)

Verdict: **CLEARED**, no findings. 531 N1 is closed. Cleared fw/v2-m4 head: e7793681.
- Its set is the next keying candidate, once its image set is checked.

## Range
- 62b1964f (cleared in 531) is an ancestor of origin/fw/v2-m4 e7793681. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+26 -15): net.rs, session.rs and forbidden.rs.
- Saved in .work/clean-room/r532/.

## Full line (rgate my7r55cq, fw-m4's log)
- `==COMMIT== e779368108f17b87e75171f4991da400b2d50e3a`.
- 325 "test result: ok", none failing, 12 ==RUN==, 12 CLIPPY-OK, FULL-LINE-OK twice (as before), no FAILED.
- "rgate: ended DONE code 0".
- Release flash A and B 224908, +416 from 62b1964f, as stated.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- **Removed asserts:** the pin counts, raised and not loosened:
  - `Timer::at(` from 3 to 4;
  - `check_ticked(` from 3 to 4;
  - `sleep_bound(p2,` from 3 to 4;
  - and the plain `crate::after_ms(ms)` pause still forbidden.

## 531 N1, closed
Outside the keyed-beside-DUC branch, a management reply's 1 ms wait for its events now:
1. sleeps to `sleep_bound(p2, until)`, so it ends at a pending unkey's RF-gone time;
2. waits out the rest of the 1 ms with `check_ticked`, whose first call ticks (`tick_key` and `tick_limits`, each followed by a check of 1027).

So every net-task sleep now takes the RF-gone wake. Item 2 can be met by argument on the release path.
- The wait still ends at `until`, so B9.4's 1 ms spacing and T-A1-38's order are unchanged.
- Waiting out with checks is the same pattern as the keyed-beside-DUC branch (0152 (a)). It happens only when the sleep was cut short.
- The session host test covers the 1 ms sleep at every 7 µs phase.

## Note for the record (not a finding)
The release images are now 160 and 192 B below the flash ceiling. Any further release-path change needs a saving with it. I would rather see the margin named in the next fix's commit than found at the build.

## Clean-room
Our own firmware. No stock behaviour.
