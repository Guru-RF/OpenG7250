# HIS gate review 316: fw/v2-m4 3d09f985..fae41eae (0152 (a) cut T3)

Requested by openg7250 on 2026-12-25. One pushed commit on the product side (the firmware). It
is cut T3, the crest factor's division in u64, paired with a small flash saving.

## Range checks
- 3d09f985, the cleared m4 head, is an ancestor of fae41eae. origin/fw/v2-m4 is fae41eae.
- There is one commit and no merges. Author and committer are on8st.
- 2 files changed, 41 lines in and 1 out: crates/radio/src/fwd_window.rs and ddc.rs.
- Saved for the record: .work/clean-room/r316/diff.txt and msgs.txt.

## Full line
rgate-test-fae41eae.log, run at the commit itself, shows:
- 325 "test result: ok", FAILED 0, FULL-LINE-OK 2;
- eleven ==RUN== and eleven CLIPPY-OK;
- "rgate: ended DONE code 0", and ==COMMIT== fae41eae;
- slot A and slot B both 226412 bytes (86.4 %), 160 bytes less.

## Clean-room scan
The scan hits only the test's PRNG seed. There are no hits for "stock", "V1.0.1", "V2.0.1" or
"factory".

## Content
- **crest_x1000.** It computes max × 1000 × n / sum, capped at u32::MAX.
  - When `checked_mul` shows the product fits u64, the division is in u64. That gives the same
    floor as u128, and the same cap.
  - Otherwise it divides in u128, as before.
  - The caller's guards are unchanged: n = 0 gives None, and sum = 0 gives Some(0). So
    crest_x1000 never divides by zero.
- **The test.** `the_crest_factor_in_u64_is_the_u128_quotient_0152_a_t3` covers:
  - the edges: max up to u64::MAX, including u64::MAX/1000 ± 1 and 2^47 ± 1; n up to
    u32::MAX; sums from 1 to u64::MAX;
  - 100 000 random cases.

  Each is compared with the u128 reference. The window's every-bin reference test still passes,
  and no asserts were removed.
- **The paired saving.** `DucStream::running` is marked `#[inline(never)]`. That moves code out
  of line and leaves the results the same.
- **A3.10's tick work.** The crest-factor value is the same, so the tick's work is kept. It is
  an exact floor, so on the safe side as before.

## Verdict
CLEARED, no findings. The cleared fw/v2-m4 head becomes fae41eae.
