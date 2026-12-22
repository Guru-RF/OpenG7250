# HIS gate review 227: fw/v2-m4 320e73f8..b6fb91b3 (fix A)

Requested by openg7250 on 2026-12-22. One commit, b6fb91b3, pushed. This is keyed 48's fix
(A), and it also answers review 220 O1.

## Range checks
- 320e73f8 is an ancestor of b6fb91b3. The range has one commit and no merges.
  origin/fw/v2-m4 is b6fb91b3. Author and committer are on8st.
- Three files changed, 219 lines in and 16 out: board/app/src/net.rs,
  crates/layout/tests/forbidden.rs and crates/radio/src/ddc.rs.
- rgate-test-b6fb91b3.log: 294 "test result: ok", FAILED 0, FULL-LINE-OK 2, ten RUN and ten
  CLIPPY-OK, "rgate: ended DONE code 0", ==COMMIT== b6fb91b3. Slot A 226100 (86.3 %), slot B
  226100.
- Saved for the record: .work/clean-room/r227/fw.diff and msgs.txt.

## The change
- **lean_in_place:**
  1. SPE off, then CR2.TSIZE = n, then SPE on and one CSTART.
  2. The FIFO is fed and drained by the byte, with at most LEAN_AHEAD (4) bytes ahead of
     those read.
  3. The transfer ends on SR.EOT once n bytes are read.
  4. OVR, MODF, or lean_poll_bound(n) status reads running out each end it with an error.
  5. On every way out: IFCR EOTC and TXTFC cleared, SPE off, TSIZE 0. On error: the error
     flags cleared, LEAN_STUCK counted, an SPI error returned.
- **Where it is used:** the kept transfers' 8-byte headers, short Read and Write and
  TransferInPlace operations, and a whole transaction of short operations up to LEAN_MAX
  (64) bytes, as one frame.
- **dma_bounded:** CsDevice::dma_in_place and the long write in transaction now go through
  keep and poll_bounded, with the kept transfers' bound and stop. No block_on is left on SPI6
  (forbidden pin).
- **Load line:** spi_dma_stuck now adds LEAN_STUCK.

## Against the manual (RM0468 Rev 3)
- **SPI6's FIFO is 8 bytes** (Table 434, §55.3, p2197). With LEAN_AHEAD 4, the receive side
  cannot overrun.
- **TSIZE is written with SPE off, and EOT ends the transfer.** §55.4.12 (p2217) says that
  with TSIZE > 0, EOT and TXC are equal, so polling EOT reliably marks the end of bus
  activity. The normal end then follows the disable procedure: EOT, the RxFIFO read (got ==
  n), then SPE = 0.
- **The error path** clears SPE in the middle of a transfer, the same abrupt stop that review
  220 accepted for a stuck transfer. The data is lost and an error is returned.
- **The next transfer starts SPI6 afresh.** After lean_in_place, SPE is off and TSIZE is 0.
  The vendored embassy driver's DMA transfers set TSIZE, SPE and CSTART themselves (review
  220, spi/mod.rs transfer_inner).
- **The bound is right for the clock.** lean_poll_bound(n) is 64n + 256 status reads. The core
  clock is HSI 64 MHz (console.rs CORE_HZ, pinned), and one byte at SPI_HZ 16 MHz is 32 core
  cycles. A moving transfer is far inside the bound, and 64 bytes stay under 1 ms (host
  test).

## The four checks
- **Traceability:** SPI6 (HIS 40, the CH394's bus) and the RM0468 register names (CR1.SPE,
  CSTART, CR2.TSIZE, SR.EOT, TXP, RXP, OVR, MODF and IFCR) are public MCU facts. No CH394 fact
  is new; the frame format is HIS 40 as cleared in review 225.
- **Tags:** none claimed.
- **Indirect leaks:** none. No stock item, value or sequence enters.
- **Safety under 0023 and 0025:** every remaining wait on SPI6 in net.rs is bounded except
  one residual (N1). A stuck SPI6 now costs a counted error, not the net task. That narrows
  KH1's exposure, and 0147's backstop covers it. No key, drive or pin path is touched.

## Scans
- **Token scan of the added lines:** SPI6, DMA, CH394, register and MHz (the SPI clock and the
  HSI core clock). All are HIS 40, RM0468 or the project's own clocks.
- **Commit-message scan:** SPI6 and DMA.

## Notes (not findings)
- **N1:** Operation::Transfer(rd, wr) still goes through embassy's per-byte
  SpiBus::transfer, which is unbounded. The pin's message says the CH394 driver uses no
  Operation::Transfer, but the pin checks only that SpiBus::transfer_in_place is absent.
  Either route Transfer through lean_in_place too, or pin that the CH394 crate never builds
  an Operation::Transfer. That can come with the next fw commit.
- **220 O1:** answered in part. Embassy's per-byte waits and the two block_on waits are gone
  from SPI6. emu's watchdog snapshot naming the T-B6-09 hang site is still to come, and with
  it the check that b6fb91b3 ends the hang, as review 220 asked: the same runs, with the hang
  gone or counted in spi_dma_stuck.

## Verdict
CLEARED, no findings. The cleared fw/v2-m4 head is now b6fb91b3. N1 goes to fw-m4. 220 O1
stays open until emu's run on this image.
