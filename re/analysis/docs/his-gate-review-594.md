# HIS gate review 594: fw/v2-m4 3ccf7001..a73711dc (C: fail-closed when an input cannot be judged)

Verdict: **FINDINGS**, one finding, one note. Cleared fw/v2-m4 head stays 3ccf7001.

## Range
- 3ccf7001 is an ancestor of origin/fw/v2-m4 a73711dc. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+216 -5): crates/radio/src/telemetry.rs, crates/safety/src/keypath.rs and crates/safety/src/limits.rs.
- Saved in .work/clean-room/r594/.

## Scans
- Diff token scan: no hits. Message scan: ADC1 and "latch".
- stock, V1.0.1, V2.0.1, factory: 0. **Removed asserts:** none.

## Full line (fw-m4's log for a73711dc)
- ==COMMIT== a73711dc262b.
- 325 "test result: ok", 0 FAILED, 12 CLIPPY-OK, FULL-LINE-OK twice, 13 ==RUN==.
- rgate: ended DONE code 0.
- Flash: A and B each 224868, C +160 on 3ccf7001. By function: limits_step +32, limits_input_cal +40, needed_inputs 72 out of line, KeyPath::new +4.
- That is under the old baseline (ef9bbf45's 225068), so the exception is not needed for C. Its four conditions apply from the next commit up.

## Content
- **Sample::missing** marks every input a failed reading leaves without a value. With no reading, all five are marked (host-tested, with laws in force or pending).
- **Limits::unjudged** runs first in step. A row in force whose input is missing:
  - unkeys in that sample (reason 4, id SENSOR);
  - trips once a stretch (bit 25, pushed in the same tick with TRIP_COUNT);
  - refuses the next key while it lasts (the SENSOR inhibit);
  - enters no fault itself;
  - lifts the inhibit when the inputs come back.

  Host tests cover all six rows times five inputs times both tx bit 4 states, every row pending (nothing judged), and once-a-stretch.
- **The plausibility row's missing branch** treats a marked sensor as bad in that sample. So a listed sensor's SENSOR_IMPLAUSIBLE comes within one tick of the Failed mark, and the detection time applies only to words that merely stop.
  - Host tests: P-SEN-2 listing forward with 3000 ms gives fault 9 in the failing sample, once; nothing listed gives no fault; words merely stopping give no fault before 3000 ms and fault 9 at it.
  - This meets 32b32083, A3.9a 1b and the point I raised on 30 Dec.
- **The key path.** It unkeys in the failing sample (0 ms after the failing tick) and refuses the next key while the reading has failed, as the T-A3-84 (e) "no fault" reading needs.

## F1: only bit 25 is set; the unreadable rows' own bits are not
- unjudged calls `self.trip(id::SENSOR)` alone. So with reason 4, LIMIT_STATUS shows bit 25 and no bit for the rows that could not be judged.
- **The spec requires more.** The paragraph above Table A3-2 (604f2bc3, cleared 577) says such a row "acts as tripped" and that "LIMIT_STATUS bit 16 + n is set for every row n tripped, LIMIT_SENSOR included". T-A3-84 (a) (877b8d44, cleared 587) requires, with reason 4, bit 16 + 2 and bit 16 + n for each other row that reader serves.
- **Failure:** T-A3-84 (a) on the model passes, but the same case on C fails. On ADC1 Failed with SWR, forward power, PA temperature, supply, current and RF-while-not-keyed in force, C sets bit 25 only, where bits 18, 19, 20, 21, 22 and 26 are wanted too. A host reading LIMIT_STATUS cannot see which rows stopped being judged.
- **Fix.** In unjudged, trip each row in force whose needed input is missing (bit 16 + n, once a stretch), as well as SENSOR. Add a host test asserting every such row's bit beside bit 25. The flash cost is a few bytes; state it.

## N1: a single input unknown, if it ever arises
- Today Sample::missing is all-or-nothing: no reading marks every input, and the per-input law test is gone, since a law in force always gives a value. So C never sees one input alone unknown, and LIMIT_SENSOR is the right id for every case it can meet.
- If a later commit marks one input missing for another reason, spec 37d264e1 wants the id of one of the rows that input feeds (2, 4 or 10 for forward), with every fed row's bit, not SENSOR.
- Pin today's all-or-nothing marking with a test, so such a change cannot slip in unseen.

## Clean-room
Our own firmware's limits and host tests. No stock behaviour; no hardware value added.
