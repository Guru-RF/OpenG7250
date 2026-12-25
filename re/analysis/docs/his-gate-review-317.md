# HIS gate review 317: fw/v2-m4 fae41eae..dceebf43 (0152 (a) cut T4)

Requested by openg7250 on 2026-12-25. One pushed commit on the product side (the firmware). It
is cut T4: `PowerLaw::mw`'s quotient, which used to be a u128 by u128 division, is now computed
in 32 shift-and-subtract steps. openg7250 asked the gate to check that the test reaches the cap
branch.

## Range checks
- fae41eae, the cleared m4 head, is an ancestor of dceebf43. origin/fw/v2-m4 is dceebf43.
- There is one commit and no merges. Author and committer are on8st.
- 1 file changed, 27 lines in and 3 out: crates/radio/src/telemetry.rs.
- Saved for the record: .work/clean-room/r317/diff.txt and msgs.txt.

## Full line
rgate-test-dceebf43.log, run at the commit itself, shows:
- 325 "test result: ok", FAILED 0, FULL-LINE-OK 2;
- eleven ==RUN== and eleven CLIPPY-OK;
- "rgate: ended DONE code 0", and ==COMMIT== dceebf43;
- slot A and slot B both 225836 bytes (86.1 %), 576 bytes less.

## Clean-room scan
The scan hits only the test's PRNG seed. There are no hits for "stock", "V1.0.1", "V2.0.1" or
"factory".

## Content
- **The bounds.** The guard `c2 == 0 || n == 0` still returns None, so den > 0.
  - x is a u16 and c1 a u32, so num = x²·c1² < 2^32·2^64 = 2^96.
  - den = n²·1000·c2 < 2^32·2^10·2^32 = 2^74, so den << 32 < 2^106 and fits a u128.
  - In the loop, den << i for i <= 31 fits too.
- **Exactness.** If num >= den·2^32, the old form's quotient is at least 2^32 and was capped to
  u32::MAX, and the new form returns u32::MAX at once. The boundary num = den·2^32 gives the
  same result both ways. Otherwise the quotient is below 2^32, and a restoring division from
  bit 31 down to bit 0 gives its exact floor. There is no reciprocal and no rounding, so the
  result is the same as the division.
- **The cap branch.** It is reached, from both sides:
  - Law (c1 u32::MAX, c2 1, n 1): den = 1000, and num ≈ x²·2^64 >= 1000·2^32 for every x >= 1.
    So x = 1 to 4095 and the three larger words all take the cap branch, and x = 0 does not.
  - Law (c1 u32::MAX, c2 1, n u16::MAX): den ≈ 1000·2^32, and the cap starts near
    x = sqrt(1000) ≈ 32. So x = 0 to 4095 crosses the boundary inside the sweep.

  Each value is compared with the old formula (`inlined`), so the branch and its edge are both
  covered. The 60 random laws add more cases on either side.
- **The test.** It covers 70 laws (10 fixed, 60 random) and every raw word from 0 to 4095, plus
  4096, 32 768 and u16::MAX. `laws_with_test_constants` (full scale 100 W, half scale) still
  passes, and no asserts were removed.
- **A3.10's tick work.** The forward and reverse powers are the same, so the limits get the
  same inputs.

## Verdict
CLEARED, no findings. The cap branch is reached by the test, at its edge too. The cleared
fw/v2-m4 head becomes dceebf43.
