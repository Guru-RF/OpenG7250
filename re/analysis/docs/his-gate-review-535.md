# HIS gate review 535: fw/v2-m4 e7793681..040ac513 (DL1's two counts, choice (a))

Verdict: **CLEARED**, no findings, one note (N1). Cleared fw/v2-m4 head: 040ac513.
- Its set is the next keying candidate. e7793681 misses 0149's 18 % (T-B10-56 and -57 at about 25 %).

## Range
- e7793681 (cleared in 532) is an ancestor of origin/fw/v2-m4 040ac513. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+300 -167): rx.rs, wakes.rs, forbidden.rs and fpga_gate.rs.
- Saved in .work/clean-room/r535/.

## Full line (rgate my8ko2pj, fw-m4's log)
- `==COMMIT== 040ac513ba120cd473e42aec30f998e1599de8dc`.
- 325 "test result: ok", none failing, 12 ==RUN==, 12 CLIPPY-OK, FULL-LINE-OK twice (as before), no FAILED.
- "rgate: ended DONE code 0".
- Release flash A 224908 (unchanged) and B 224940 (+32): 160 B under the ceiling on both, named as asked. The A and B slots link at different addresses, as the emu-keys pair already differs.

## Scans
- Diff token scan: no hits. Message scan: Exti, TIM6, kHz.
- stock, V1.0.1, V2.0.1, factory: 0.
- **Removed asserts:** 23 DL1 pins changed for the two counts, 40 added. The floor is stricter (10 % to 20 %). Tests fail with the cap at 500 (3 of 4).

## Content
`drdy_admit` admits a serve only if both counts hold:
- `svc < DRDY_BUDGET_US` (500, from 0 in each slice, as on 987f7d80);
- `busy < DRDY_VECTOR_CAP_US` (750, the whole vector, carried, the bucket draining 750 a slice).

`drdy_serve_again` is judged against the cap. The service time is added after the serves from TIM6's counter; only EXTI15_10 at P1 touches these atomics, and TIM6 at P0 does not.

| My condition | Shown by |
|---|---|
| (1) the cap is not reached at normal load | at 192 kS/s with emu-ddc0's counted costs, the cap sheds nothing; vector peaks 618 µs at one instruction a cycle and 683 µs at emu's x1.35, at the 52.8 kHz tolerance; margin 67 µs on emu-ddc0 at emu's time, about 83 µs on release |
| (2) the service count sheds as on 987f7d80 | 12.5 % at 48 kHz, as the 987f7d80 model |
| (3) the floor assert raised | 10 % to 20 % of a ms, at least 23 % over every 4 and 8 ms |
| (5) the flash margin named | 160 B on both slots |
| (4) the storm-at-floor run | emu's run on the new set |

## Note
**N1. Two figures to carry into the runs.**
- **The floor with 900 µs blocks** is 19 % of every 8 ms, below the 20 % per-ms assert's figure (which holds for the per-entry form). Item 8's storm-at-floor run should use that worst form, 900 µs blocks back to back (emu's T-B6-09 shape), and name the share it gives the thread.
- **At the 52.8 kHz tolerance** the service sheds 22.3 % against the 987f7d80 model's 20.4 %, from the counted service being 583 instructions against 574. 0149's 18 % is judged at nominal by T-B10-56 and -57 on the new set. They must show it. If they land near the limit, the 9 instructions are where to look.

## Clean-room
Our own firmware. No stock behaviour.
