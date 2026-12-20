# HIS gate review 178

- Range: fw/v2-m4 e73170ed..655ceb75 (three commits, no merges). e73170ed is an ancestor of 655ceb75.
- Cleared HIS base: his/next 40d38eb1.
- Verdict: **CLEARED, no findings.** Cleared fw/v2-m4 head 655ceb75.

## Logs

fw-m4's rgate-test-5c3c4ca8.log, rgate-test-d65ef6df.log and rgate-test-655ceb75.log each have:

- "test result: ok" ×285 and "test result: FAILED" ×0;
- FULL-LINE-OK;
- "rgate: ended DONE code 0";
- the ==COMMIT== line with the full id;
- "rgate-job: og7250 at <id>".

## Commits

### 5c3c4ca8: the 100 ms forward-power window from 10 ms block totals

- The window behind A3.4c's forward-power row is now made from per-block totals: 11 slots of 10 bins each. Only the bins of the two end blocks are walked.
- The window adds up its quantities with max, saturating sums and plain sums. All of these are associative and commutative, so the block grouping gives the walk's result exactly.
- The block totals take each bin's growth as the bin is written. Every field of a bin only grows.
- The host test compares the result with the old full walk (`window_ref`) after every step of random runs. The runs cover:
  - the writers the board uses;
  - gaps past whole blocks and past the window;
  - the ring's wrap and late writes;
  - values up to near u64::MAX, where the saturating sums saturate.
- A second test bounds the work at 18 bins and 10 blocks for a full window.
- This is a pure computation, and the safety row's input is unchanged.

### d65ef6df: the status packet from every 1027 check while unkeyed

- While unkeyed, the High Priority status packet now goes out from every 1027 check once it is due (`P2::status_check`). Before, only the pass's tick sent it, and that could hold it 71 to 77 ms in a DDC0 catch-up pass. emu saw this on e69e873d.
- The period counts from the last due time, so a gap is at most 50 ms plus the longest stretch between checks: about 55 ms (T-B9-01, B9.4).
- The keyed path (`status_keyed`) is unchanged.
- This is a spec-timing matter, with no hardware content.

### 655ceb75: the published reading's registers cached

- Since 60ba7743, limits_step has run limits_input a second time for the registers when the fresh reading differs from the published one. The registers of that second run are now cached against three keys:
  - the published reading;
  - the band;
  - a calibration generation, bumped at every write of CAL or P6.
- The cache holds **only the registers** (TLM_* and the status words of B9.4). The limits' sample `s` is still made from the fresh reading at every safety tick, as review 171 cleared. So no safety decision reads cached data.
- The calset host test shows that limits_input's registers depend only on the reading, the band and the calibration, not on the time.
- The calibration writes and limits_step both run on the net task, the thread-mode executor (ThreadMutex), so the generation cannot race the cache.

## Interfaces

- The registers, status words and SENSORS_RAW keep their values and their 10 ms published cadence.
- The unkeyed status packet now has a tighter gap, still inside B9.4.
- No pin, register map, ADC setting or bus changes.

## Scans

- The token scan of `git diff e73170ed 655ceb75` gives 16 lines: the word "registers" in comments, and test Raw values and a random seed in host tests. All are fw-internal.
- The commit-message scan hits "register" six times, as TLM registers.
- No stock-firmware content, no crystal, clock or EEPROM content, and no local paths.

## Safety (0023, 0025)

- The forward-power row's window is exact, so its result is unchanged.
- The limits keep the fresh reading.
- No limit, keying or ending path changes.
