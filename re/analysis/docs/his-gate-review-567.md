# HIS gate review 567: fw/v2-m4 5496b50b..c2ccb13a ((b): DL1's guarded stores)

Verdict: **CLEARED**, no findings. Cleared fw/v2-m4 head: c2ccb13a.

## Range
- 5496b50b is an ancestor of origin/fw/v2-m4 c2ccb13a. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+33 -9): rx.rs, forbidden.rs and fpga_gate.rs.
- Saved in .work/clean-room/r567/.

## Scans
- Diff token scan: no hits. Message scan: EXTI only.
- stock, V1.0.1, V2.0.1, factory: 0.
- **Removed asserts:** dl1_leave's full-body pin and the admit pin are rewritten to the new bodies, still verbatim (with `kept` and the guarded stores). They are not weakened. The store counts (2, 3, 2) are unchanged.

## Full line (fw-m4's log for c2ccb13a)
- ==COMMIT== c2ccb13a37c0.
- 325 "test result: ok", 0 FAILED, 12 CLIPPY-OK, FULL-LINE-OK twice, 13 ==RUN==.
- rgate: ended DONE code 0.
- Flash: A 224740 (-32), B 224772 (unchanged). B is 32 over A again, the per-revision padding of 542 N2. Counted on B, the margins are 296 and 328.
- The release compare (fw-m4's): EXTI15_10 248 to 242 bytes (dl1_leave runs in a release's vector too); .text -8, padding -24. It goes into the symbol re-check on the next set, with 565 N3 and 566.

## Content
- **The admit.** It loads `kept` once and stores the slice, the service's time and the vector's time only when `slice != kept`.
- **The leave.** It stores the slice and the service's time only when the slice changed. The vector's time it stores always.
- **Why the skipped stores keep the same state.** In the slice kept, drdy_admit returns (slice, svc, busy) unchanged, and drdy_leave returns (slice, svc, busy + spent). New host checks inside 99e5f0af's differential test cover this over the edge values (0, 1, 499 to 751, 5000, u32::MAX). So the stores skipped would have written back the values just read.
- **No new race.** The three statics are written only by EXTI15_10's handlers, which do not nest. The service's own store of DL1_SVC_US after the serves is unchanged. If anything, skipping the write-back narrows the window in which a thread-mode reset of these statics could be overwritten.
- **The margin is stated as asked.** 677 instructions an entry, at 52fcfaa7's 676, which emu measured at 16.7 %: about 1.3 points under 18 % on emu. Nothing is known for a radio until the measurement build's bench check.

## Date correction (for the docs already on origin)
- Reviews 555, 564, 565 and 566 say "31 Dec" in places. Each of those dates was 30 Dec 2026:
  - my acceptance of the WATCH release change (566);
  - my DWT and never-resets conditions (565);
  - the bisect, the floor and the emu findings quoted in 555 and 564.

## Clean-room
Our own firmware's interrupt accounting and host tests. No stock behaviour; no hardware value added.
