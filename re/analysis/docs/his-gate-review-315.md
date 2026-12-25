# HIS gate review 315: fw/v2-m4 9028cc17..3d09f985 (0152 (a) cut T2)

Requested by openg7250 on 2026-12-25. One pushed commit on the product side (the firmware). It
is cut T2: the PA-temperature filter's step, `limits::one_minus_exp_neg_q32`, done in u64.

## Range checks
- 9028cc17, the cleared m4 head, is an ancestor of 3d09f985. origin/fw/v2-m4 is 3d09f985.
- There is one commit and no merges. Author and committer are on8st.
- 1 file changed, 56 lines in and 5 out: crates/safety/src/limits.rs.
- Saved for the record: .work/clean-room/r315/diff.txt and msgs.txt.

## Full line
rgate-test-3d09f985.log, run at the commit itself, shows:
- 325 "test result: ok", FAILED 0, FULL-LINE-OK 2;
- eleven ==RUN== and eleven CLIPPY-OK;
- "rgate: ended DONE code 0", and ==COMMIT== 3d09f985;
- slot A and slot B both 226572 bytes (86.4 %), 384 bytes less.

## Clean-room scan
The scan hits only the test's PRNG seed. There are no hits for "stock", "V1.0.1", "V2.0.1" or
"factory".

## Content
- **The arithmetic.**
  - Below dt = 2^32 ms, a = (dt << 32) / tau is computed in u64. Past that it is computed in
    u128 and clamped to u64::MAX.
  - The only caller, the filter at limits.rs line 725, returns x directly for dt >= 20 tau.
    Within dt < 20 tau the quotient is below 20·2^32 < 2^37, so the clamp never acts where the
    step is used.
  - After the halving b < 2^26, so b², b³ and b⁴ (each shifted by 32) fit u64. e <= 2^32, and
    its squaring back is a u128 product shifted by 32, with no division.
  - tau == 0 still returns ONE.

  The integers are the same as in the u128 form.
- **The tests.** `the_filter_step_in_u64_is_the_u128_one_s_0152_a_t2` compares the new step
  with the old u128 form (kept as `_ref`), for every dt below 20 tau up to 3000. It also checks
  the edges at 20 tau and 2^32 ± 1, and 2000 random dt, over 15 taus from 0 to u32::MAX. For
  tau = u32::MAX that range reaches the u128 branch. The f64 test is unchanged. No asserts were
  removed.
- **A3.10's tick work.** The PA-temperature limit gets exactly the same filtered value, and the
  tick period is unchanged. The temperature check itself is untouched.
- **HIS.** None is needed.

## Verdict
CLEARED, no findings. The cleared fw/v2-m4 head becomes 3d09f985.
