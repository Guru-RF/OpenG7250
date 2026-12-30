# HIS gate review 569: fw/v2-m4 c2ccb13a..b71738c9 ((A): the shed-loss count)

Verdict: **CLEARED**, no findings. Cleared fw/v2-m4 head: b71738c9.

## Range
- c2ccb13a is an ancestor of origin/fw/v2-m4 b71738c9. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+182 -1): board/app/src/rx.rs, crates/radio/src/ddc.rs and crates/layout/tests/forbidden.rs.
- Saved in .work/clean-room/r569/.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- **Removed asserts:** the shed path's pin (forbidden.rs 131) is rewritten to the new body, verbatim, naming WATCH.shed() and RING.push_lost. It is stricter.

## Full line (fw-m4's log for b71738c9)
- ==COMMIT== b71738c9e55d.
- 325 "test result: ok", 0 FAILED, 12 CLIPPY-OK, FULL-LINE-OK twice, 13 ==RUN==.
- rgate: ended DONE code 0.
- Flash: A 224740, B 224772, both unchanged. The shed path is dead code in a release (no permit), so no function compare is due.

## Content, against my (A) choice
- **DrdyWatch::shed().** It moves the grid one period as if served on time:
  - due plus a period;
  - last_us plus a period, with the ns below 1 us carried in shed_ns, so no drift over long runs;
  - the period measure begun again.

  It returns the blocks to count now, and the shed path pushes them into the ring's loss: blocks × PER_DRDY samples, through RING.push_lost. note_loss merges losses at the same head into one gap, so rx_lost counts the skipped packets and never more.
- **Warm-up and start.** Before the start's first service a shed counts nothing. Inside the start's warm-up it counts nothing either. A post-loss warm-up that ends on a shed counts its owed edges once, as its last service would.
- **Producer side only (my (2)).** shed() and push_lost run in the DRDY interrupt alone. It is the ring's only producer, together with serve_drdy in the same non-nesting handler. push_lost touches the producer side only (the dropped count, and the head's gap queue released with Release, read with Acquire). The commit names this.
- **The tests I asked for:**
  1. **(i) Every block once.** 20 runs of 60000 random served, shed and missed edges. With no edge missed, every block is taken or counted lost exactly once. With missed edges, each late service counts by spec d0d7f63's estimate rounded up, at most one over, as before.
  2. **(ii) Recovery after sheds.** After 1, 2, 7, 63 to 65 and 1000 sheds, and past the long-gap span, the next service is Take, each shed counted once, nothing added by time, then ten on-time services. The grid's phase is kept.
  3. **(iii) No late service.** No service is late, and gap_max_us stays one period's: rx_late is unchanged where nothing is late.
  4. **(iv) The never-served state.** After the first service, with every edge shed (the stopped-counter fail-safe), every block past the warm-up is counted. So rx_lost rises instead of staying silent.
- **Cost.** A served entry is unchanged (677). A shed costs 93 to 167 instructions with the watch running (+5 before a stream's first service). In a storm the cap counts the dearer sheds. The floor commit 4ed22ca2 restates the floors at those costs, and I check SHED_ENTRY and the sweep there.

## Clean-room
Our own firmware's loss accounting and host tests. No stock behaviour; no hardware value added.
