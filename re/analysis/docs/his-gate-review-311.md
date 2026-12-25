# HIS gate review 311: fw/v2-m4 13189f40..52fd8237 (0152 (a) cut 0)

Requested by openg7250 on 2026-12-25. One pushed commit on the product side (the firmware). It
is 0152 (a)'s cut 0, which removes the latent radio hazard named in fw-m4's cost report:
swr_x1000's u128 Newton square root.

## Range checks
- 13189f40, the cleared m4 head, is an ancestor of 52fd8237. origin/fw/v2-m4 is 52fd8237.
- There is one commit and no merges. Author and committer are on8st.
- 4 files changed, 86 lines in and 28 out: crates/radio/src/telemetry.rs, board/app/src/telemetry.rs,
  crates/radio/src/calset.rs and crates/layout/tests/forbidden.rs.
- Saved for the record: .work/clean-room/r311/diff.txt and msgs.txt.

## Full line
rgate-test-52fd8237.log, run at the commit itself, shows:
- 325 "test result: ok", FAILED 0, FULL-LINE-OK 2;
- eleven ==RUN== and eleven CLIPPY-OK;
- "rgate: ended DONE code 0", and ==COMMIT== 52fd8237;
- slot A and slot B both 226956 bytes (86.6 %), 800 bytes less than before.

## Clean-room scan
The scan hits only the firmware's own names (registers, limits_input_cal). There are no hits
for "stock", "V1.0.1", "V2.0.1" or "factory".

## Content
- **swr_x1000.** The guard `f == 0 || r >= f` still returns u32::MAX. Below it, Γ² in 10⁻¹⁸ is
  `r·10¹⁸ / f`, which is below 10¹⁸, below 2⁶⁴, for every r < f. So the cast to u64 is exact,
  and `u64::isqrt` gives the floor, as the forward-power window's square root does. The division
  before it and the rounding after it are unchanged.
- **The tests.**
  - The new form equals the old u128 Newton (kept as `isqrt_ref` and `swr_ref`) over about
    100 000 random pairs and the edge pairs (f from 1 to u32::MAX; r of 0, 1, f/2, f-1 and f).
  - The u64 bound is asserted at r = f - 1, f = u32::MAX.
  - The floor is checked at k² - 1, k² and k² + 1, up to k = 999 999 999.
  - Together these replace the old isqrt boundary test, and they keep its boundary case
    (m4-plan H1).
- **The tick.** limits_input_cal takes `regs`, and the board's tick asks for the registers only
  when the fresh reading is the published one (`own = published == raw`). Otherwise it takes
  the cache or computes the published reading's registers, as before.
  - Before this change the registers of a non-published reading were computed and then not
    used, so the published registers are the same.
  - The sample is the same either way. A unit pins that for None and Some.
  - The limits_step build pin takes the new order.
- **A3.10's tick work.** The SWR limit is still `safety::limits::swr_above` on the fresh powers,
  every tick (limits.rs 811 and 821, as the gate's cost notes checked). It does not read the
  register's swr_x1000, so the safety check is untouched, and the tick period stays 2 ms.
- **HIS.** Nothing here depends on a chip fact.

## Verdict
CLEARED, no findings. The cleared fw/v2-m4 head becomes 52fd8237.
