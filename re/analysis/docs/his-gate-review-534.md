# HIS gate review 534: tb/v1.1 5733b025..1609032a (T-A3-76's coverage, only retunes that need a move)

Verdict: **CLEARED**, no findings. Cleared tb/v1.1 head: 1609032a.

## Range
- 5733b025 (cleared in 530) is an ancestor of origin/tb/v1.1 1609032a. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+112 -12): testbench/t_emu_a3.py and unit/test_a3_76_coverage.py.
- Saved in .work/clean-room/r534/.
- **Units:** I ran the full discover on a detached checkout of 1609032a, since removed: 2149 tests OK.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
This relaxes a coverage check after it failed on the candidate, so I read it for whether it can pass anything it should not.
- **Only coverage changes.** The lag check, `settle_before_rf` and the order check are untouched. The 0.9 share stays, and `need > 0` is required.
- **The learned table.** `learn_band_words` runs only on the emulator (`p.emu()`). It makes one short PTT key per BANDS_HZ entry, and takes the relay word in force after the unkey. The run picks its bands from the same BANDS_HZ tuple (`rnd.choice`), so the table lookups are exact.
- **`needs_move` is strict.** A retune needs a move unless both bands' words are known and equal. An unknown word counts as needing a move.
- **The run's own words override the learned ones** (`word.update(seen)`).
- **The learning keys' moves before the run's mark are subtracted** from `changes`. That can only lower the count, the strict side.
- **The bands sharing a word are named in the detail,** so the smaller denominator can be read off each run. Without learned words (the model) the old count stays, named "no band words learned".
- The words are our own firmware's band relay words, which the emulator logs. No stock value enters.

Not judged here: openg7250's context that all three T-A3-76 tries on e7793681 passed the lag check (1001 of 1001 within `t_step`, latest 0.44 to 0.52 ms) and `settle_before_rf` (shortest 20.000 ms). That is item 2 and item 7's evidence, judged from emu's logs in the clearance review.

## Clean-room
Judging code. No stock behaviour.
