# HIS gate review 598: fw/v2-m4 159afe9d..f888c625 (the 1027 stamp after Sn_RX_RSR shows the datagram)

Verdict: **CLEARED**, no findings, one note. Cleared fw/v2-m4 head: f888c625.

This fixes emu's f82g case on 040ac513: reason 2 at KT 100, 0.7 ms early (B10.5, spec c2232be0).

## Range
- 159afe9d is an ancestor of f888c625. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files: board/app/src/net.rs, crates/layout/tests/forbidden.rs, crates/safety/src/keypath.rs.
- Saved in .work/clean-room/r598/.

## Scans
- **Diff and message token hits:** Sn_RX_RSR, EXTI15_10, "register". These are the CH394 socket register and the DRDY vector, both cleared HIS names already used on the product side. No new hardware fact.
- stock, V1.0.1, V2.0.1, factory: 0.
- No asserts removed.

## Full line (fw-m4's log rgate-test-f888c625)
- ==COMMIT== f888c6251fbe; the tested tree is the pushed tree (c3e128df).
- 325 ok, 0 FAILED, 12 CLIPPY-OK, FULL-LINE-OK twice, 13 ==RUN==.
- DONE code 0.
- Flash: A and B each 225028, +32 (read_1027 +30, plus 2 bytes of padding). Under 1 KB.

## Content
- **The fix.** read_1027 runs hp_may_read, then one rx_pending(1 << S1027) (Sn_RX_RSR), and stamps `t = crate::now()` only after that.
  - When the socket is empty the loop breaks.
  - A read error also breaks the loop. That is the safe direction: no packet is read, so the keyed timeout runs on.
- **Early side closed.** A datagram can no longer carry a stamp from before its arrival.
- **Late side.** The stamp lags the arrival by at most the wait before the read plus the RSR read (about 0.8 ms worst), plus any preemption. That is well inside KT + 10 ms.
- **The pin** (forbidden.rs): the order hp_may_read, then rx_pending, then the stamp; one stamp in the loop; that stamp goes to p2.cnc; no udp_recv_tail before it.
- **The host model:**
  - waits of 60, 750 and 800 us, with the arrival inside the wait;
  - check phases across the ms, five tick phases, KT 100 and 500;
  - never at or before KT after the arrival, always by KT + 10 ms;
  - the old stamp gives 99.25 ms (0.75 ms early) and the new one is on time. That is the f82g shape, reproduced.
- **My (2), the stamp list.** Every bound that counts from a stamp is listed with its stamp point: keyed timeout, CWX cap, KH1 backstop HP stamp, safety tick, DUC underrun, maximum TX, t_rf_off, t_blank and the hang delay.
  - Only the 1027 arrival was early, and it is fixed here.
  - The backstop's stamp comes later than the arrival by under 1 ms of its 20 ms margin. That is the late, safe direction.

## N1: a test's doc comment moved onto the wrong test
- The new test's `///` block was inserted between 597's test doc and its `#[test] fn`.
- rustdoc joins the two blocks onto the new test. 597's test (keyed_timeout_never_before_kt_after_the_read_at_any_phase_...) now has no doc, and the stamp test carries both.
- Move 597's block back above its own test in the next commit on keypath.rs. Cosmetic; not blocking.

## Clean-room
Our own firmware's read order and host model. The register names are cleared HIS names. No stock behaviour.
