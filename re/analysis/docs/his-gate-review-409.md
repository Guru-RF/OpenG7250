# HIS gate review 409: tb/v1.1 82070d88..1144499a

Verdict: **CLEARED**, no findings. One note (N1).
Cleared tb/v1.1 head: 1144499a.

## Range
- 82070d88 is an ancestor of origin/tb/v1.1 1144499a. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+118 -1): testbench/t_emu_a3.py and unit/test_a3_76_coverage.py (new, 4 tests).
- Saved in .work/clean-room/r409/.
- **Units:** I ran the full discover on a detached checkout of 1144499a, since removed: 1976 tests OK, as tb reports.
- openg7250 reports the model: U 998 of 998 retunes needing a move, S 998 of 998 (one model word per band).

## Scans
- Diff token scan: no hits. Message scan: "MHz" in the band names.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
- **coverage_by_words.**
  - It records each key's band and the relay word in force at the end of each key's window.
  - It learns one word per band: the most common among keys that reached SEND.
  - A retune needs a move only where its two bands' words differ.
  - Moves are judged at 0.9 of the keyed retunes that need one, and the check fails if none needs one.
  - The bands sharing a word are named, along with up to 5 needed-but-missing moves (retune, time, bands).
  - Retunes next to a missed key are left to the keys check.
  - Where keys and retunes are not one to one, the earlier count is used.
- **Why.** emu's 894 of 1000 on cd323efe came from the bench's seed giving retunes between bands that one low-pass word serves, for example 24.94 and 28.5 MHz, and 18.1 and 21.2 MHz. P-RF-1, which bands share a word, is still pending. Counting every band change as a needed move was a false fail.
- **It stays a coverage check.** It does not judge A3.9a items 3 or 4; the order and the keys are judged apart, as before.
- **Clean-room.** Judging code. No stock behaviour, no hardware fact.

## Note
- **N1. The words are learned from the image, so a wrong band-to-word mapping cannot show here.**
  - If the image chose the same low-pass word for two bands that should differ, this row would count them as sharing and ask no move.
  - Only a word that never changes fails it, through `need > 0`.
  - That is acceptable for a coverage row while P-RF-1 is pending. But the mapping itself needs its own judge: the image's word per band against the band table, once P-RF-1 or HIS 85's low-pass bank gives one.
  - Until then, the named shared groups in the result are the thing to read, and they should be checked against what is known of the bank.
