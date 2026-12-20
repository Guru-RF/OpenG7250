# HIS gate review 190: fw/v2-m4 3df66481..12d05d7a (item B, 32-bit divides)

Requested by openg7250, 2026-12-20. Range on origin, fetched.

## Range

- 3df66481 is an ancestor of 12d05d7a; one commit, no merges.
- Files: radio/src/udiv.rs (new), fwd_window.rs, duc_fifo.rs, lib.rs. No product/spec change
  (diff against the spec import 1cfa6928 empty, as in review 189).
- Author and committer on8st.

## Scans

- Token scan of the diff: hits only `0xFFFF`, `0x7FFF` (divisor bounds), the 16-bit limb mask and
  the xorshift test seed `0x2545_F491_4F6C_DD1D`. Arithmetic, not register or pin values.
- Commit-message scan: `0xFFFF`, `0x7FFF`, same meaning. The message names the disassembly of the
  product's own image 3683aa56-emu-keys-ddc0 (calls to the compiler's 64-bit division routine);
  no stock item, no hardware fact.

## Content

- `udiv::div_rem(x, d)`, d in 1..=0xFFFF: one 32-bit divide while x < 2^32, else four 16-bit
  long-division steps. Checked by hand: r < d <= 0xFFFF keeps `(r << 16) | limb` below 2^32 and
  each digit `cur / d` below 2^16, so the quotient assembles exactly. Host test at the edges and
  80 000 random values for each of the ten firmware divisors.
- `FwdWindows::window`: divides once, then steps bin slot i (mod BINS = 100), block offset
  (mod BLOCK_MS = 10) and block slot k (mod BLOCKS = 11). The whole-block jump adds BLOCK_MS to
  i with one wrap (BLOCK_MS < BINS) and advances k by one with offset still 0; `off == 0` equals
  the old `is_multiple_of(BLOCK_MS)`. Same walk as before; the random test against window_ref
  is kept.
- `slot`, `grown`, `DucFifo::consume_into`: the same quotients and remainders through div_rem
  (per_ms by 192).
- Safety under 0023 and 0025: no limit, threshold, order or frame changes. Only the time per
  call goes down, so the 6990 us chain bound of review 188 still holds as an upper bound.
- No HIS content and no stock behaviour: a compiler-runtime cost on our own image.

## Test log

fw-m4's rgate-test-12d05d7a.log: "test result: ok" x285, FAILED x0, FULL-LINE-OK, "rgate: ended
DONE code 0", ==COMMIT== 12d05d7a.

## Verdict

CLEARED, no findings.

- N1 (note only): the commit message gives flash slot A as 227780, the request 227764. Both are
  86.9 %, so it does not matter for the gate. The next image set's BUILD.txt settles the figure.
