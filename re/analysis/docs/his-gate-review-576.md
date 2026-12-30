# HIS gate review 576: fw/v2-m4 357e1353..4ed22ca2 (the floor as measured, (x))

Verdict: **CLEARED**, no findings, two notes. Cleared fw/v2-m4 head: 4ed22ca2.

## Range
- 357e1353 is an ancestor of origin/fw/v2-m4 4ed22ca2. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+48 -4): crates/safety/src/fpga_gate.rs, its DL1 tests only.
- Saved in .work/clean-room/r576/.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0. **Removed asserts:** none. The 19 % comment is narrowed to the 400 and 100 points it holds for, with the dip below 19 % named.

## Full line (fw-m4's log for 4ed22ca2)
- ==COMMIT== 4ed22ca2d5c2.
- 325 "test result: ok", 0 FAILED, 12 CLIPPY-OK, FULL-LINE-OK twice, 13 ==RUN==.
- rgate: ended DONE code 0.
- Flash: A and B each 224740, unchanged (tests only). Margins 328 and 360.

## Content, against my (x) conditions
- **SHED_ENTRY = 167.** This is the CYCCNT line's static shed count with the watch running, the dearest shed after b71738c9 ("93 to 167"). 357e1353 did not change the shed path. See N1.
- **RADIO_FACTOR 3/2 is stated, not measured,** in the constant's own text: "until the measurement build's bench check measures it". This is what I asked to see named.
- **The 900 us form.**
  - It is swept over every shed cost from 167 to 250 cycles: step 1, the whole range from the build's count to its radio bound.
  - It asserts at least 168 per mille (16.8 %) of every 8 ms to thread mode, the gap bound at each cost, and `lowest == FLOOR_8MS_PERMILLE`.
  - So the floor is the sweep's own lowest, not a margin under it. This is (x) as I chose it: the floor stated as measured, never a fixed value.
- **The per-entry form** (1400-cycle blocks) is swept at 153 (040ac513's) and the same 167 to 250. Every slice stays at its floor, with at least 23 % over every 4 and 8 ms.
- **400 and 100 kept** as extra points at 19 %.
- spec A3.10 (553, 545) states no floor figure. The floor is a firmware figure judged by the storm-at-floor run, so no spec change is due.

## N1: SHED_ENTRY is a hand-copied constant
- 167 comes from fw-m4's script on the build's image and is written into the test by hand. A later change to the shed path would leave the floor test judging the old cost.
- Until a build check ties them, every review of a commit that touches the DRDY vector re-counts the shed entry and checks SHED_ENTRY against it. I will ask for that on each such review. fw-m4 could put the count into the full line's output.

## N2: (f)'s duty at 16.3 %
- tb's (f) holds 16.3 %, the TIM6 line's lower floor, below this line's 16.8 %. That leaves thread mode less than the CYCCNT floor promises, so a pass at 16.3 % covers this line too.
- This conservative choice is accepted. A fail at 16.3 % on a CYCCNT image would need a rerun at 16.8 % before it counts against this line.

## Clean-room
Our own firmware's host tests. No stock behaviour; no hardware value added.
