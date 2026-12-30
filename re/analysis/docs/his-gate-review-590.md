# HIS gate review 590: tb/v1.1 7dd8bdbf..8d7922c2 (T-A3-84 with its reference-model work)

Verdict: **CLEARED**, no findings, two notes. Cleared tb/v1.1 head: 8d7922c2.

## Range
- 7dd8bdbf is an ancestor of origin/tb/v1.1 8d7922c2. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+576 -16):
  - product/refmodel: main.rs, radio.rs, safety.rs and tests/safety.rs;
  - testbench: catalogue (build.py, json, md), docs/testlist-format.md, __main__.py, t_a3_84.py (new) and unit/test_a3_84.py.
- Units: 2251 OK, run by the gate on a detached worktree at 8d7922c2. The refmodel's cargo tests (228 passed, debug and release) are tb's report; I did not run them.
- Saved in .work/clean-room/r590/.

## Scans
- Diff token scan: no hits. Message scan: ADC1 and HIS 85 (cleared HIS), and "latch".
- stock, V1.0.1, V2.0.1, factory: 0. **Removed asserts:** none.

## Content
- **The model's ADC1.** sensor.reader {failed} fails ADC1. The sensors it serves are taken from cleared HIS 85: forward, reflected, PA temperature, supply and current.
  - While failed, its sensors read missing, and a sensor P-SEN-2 lists is detected at once (spec 32b32083).
- **safety::unreadable.**
  - A failed reader makes every row it serves unreadable (2, 3, 4, 5, 6, 10) and unkeys with LIMIT_SENSOR (9).
  - Otherwise each missing sensor makes its own rows unreadable (ROWS_OF), and the model unkeys with the lowest id. See N1.
  - Keyed with TX enabled, the unkey is reason 4 with that id, with LIMIT_STATUS bit 16 + n for every unreadable row, before SENSOR_IMPLAUSIBLE in the same tick.
  - try_key refuses while any input is unreadable, armed or keyed, not latched.
- **sen2.set** replaces the simulated P-SEN-2. testlist-format v1.13 names both model fixtures.
- **t_a3_84** (host target; needs power.cycle, rf.log, sen2.set, sensor.reader, sensor.set). An unlocked model runs (a), (b), (c) and (e), with (d) a part; a locked model runs (d), with the rest parts. A power cycle comes between cases, and the reader and P-SEN-2 are restored at the end.
  - **(a)** RF off within 10 ms, reason 4 with id 9 and bits 25, 18 and each row ADC1 serves, or reason 5 with bit 25, the next edge refused, not latched. This is spec 877b8d44.
  - **(b)** armed: refused, not latched.
  - **(c)** reason 4 id 5, bit 21 set, bit 25 clear.
  - **(d)** locked: LIMIT_STATUS bits 16 and up clear, no fault.
  - **(e)** P-SEN-2 listing only the second reader's sensor: reason 4 with LIMIT_SENSOR required, no fault, refused while failed, not latched, the new-edge form as information. Either form passes after recovery, as in 587.
- It is not run live yet (the model check comes after emu's smoke).

## N1 (for spec): one sensor feeding several rows
- spec 604f2bc3 says a single row's value unknown for another reason unkeys with that row's own id. But one missing sensor can feed several rows: forward feeds SWR 2, forward power 4 and RF-while-not-keyed 10. The spec does not say which of those ids the one unkey carries.
- The model picks the lowest id (2), and tb flags it. That is a fair deterministic choice, but it is the model's own, not the spec's.
- spec should state the rule: the lowest id among the rows that sensor feeds, or any of them with every row's bit set. Then a firmware cannot fail on the model's choice. For spec's next commit.

## N2: the model's second reader is a model construct
- The second reader (PA temperature sensors 1 to 3, kind 2 index 1 to 3) is labelled model-only in the code and the testlist format. It is not read from HIS.
- Keep it so. The product side must not take it as the board's reader layout. HIS 85 names ADC1's sensors only. Any second reader on the board would come through his/next and this gate.

## Clean-room
Reference-model and test code on our own firmware's behaviour. ADC1's sensors are cited from cleared HIS 85. The second reader is a labelled model construct. No stock behaviour.
