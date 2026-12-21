# HIS gate review 220: fw/v2-m4 3556edf9..f0d1c1f5

Requested by openg7250 on 2026-12-21. One commit, f0d1c1f5, pushed. It bounds every wait on
a kept SPI6 DMA transfer, after emu's b609d, b609n and b609p hangs on 943d0290. In those
runs the net task stopped, the watchdog task stopped with it on the same executor, and the
IWDG reset the image about 1.9 s later.

## Range checks
- 3556edf9 is an ancestor of f0d1c1f5. The range has one commit and no merges.
  origin/fw/v2-m4 is f0d1c1f5. Author and committer are on8st.
- Five files changed, 156 lines in and 22 out: board/app/src/net.rs,
  crates/layout/tests/forbidden.rs, crates/radio/src/ddc.rs, crates/radio/src/mgmt.rs and
  crates/radio/tests/mgmt.rs.
- rgate-test-f0d1c1f5.log: 294 "test result: ok", FAILED 0, FULL-LINE-OK 2, ten RUN and ten
  CLIPPY-OK, "rgate: ended DONE code 0", ==COMMIT== f0d1c1f5.
- fullline-f0d1c1f5.out: app-a 229828 (87.7 %), app-b 229844.
- Saved for the record: .work/clean-room/r220/fw.diff, msgs.txt and spi_mod.rs (the vendored
  embassy-stm32 0.6.0 SPI driver at f0d1c1f5).

## The change
- **ddc::dma_bound_us(len):** four wire times at the project's 16 MHz SPI clock plus 500 us,
  3388 us for 1444 bytes. ddc::dma_overdue compares on the wrapping 32-bit clock, and host
  tests cover the edge and the wrap.
- **CsDevice::wait_kept:** finish_write, finish_read and abort_read (and Drop, through
  finish_write) now wait only here. The loop polls first and checks the bound second, so a
  transfer that has already ended is always closed normally and never stopped. kept_at is
  stamped just before the first poll, which starts the transfer, in both start_write and
  start_read. A long net pass between start and finish only makes the first poll in
  wait_kept find the transfer ended.
- **CsDevice::stop_kept:** in this order:
  1. drops the future (embassy's BDMA Transfer::drop clears EN);
  2. clears SPE in SPI6_CR1;
  3. clears TXDMAEN and RXDMAEN in SPI6_CFG1;
  4. raises CS and clears the error flags;
  5. counts the stop and returns spi::Error::Overrun.
- **Load line:** spi_dma_stuck goes at the end of the line. The bound goes from 1770 to 1800
  and the floor from 1680 to 1720.
- **Forbidden pin:** every_wait_on_a_kept_spi6_transfer_is_bounded_b609d.

## Against the manual
- **The stop's order is RM0468's.** RM0468 Rev 3 §55.4.14 (p2220): "To close communication
  it is mandatory to follow these steps in order: 1. Disable DMA request for Tx and Rx in the
  DMA registers ... 2. Disable the SPI by following the SPI disable procedure. 3. Disable DMA
  Tx and Rx buffers by clearing the TXDMAEN and RXDMAEN bits in the SPI_CFG1 register."
- **The disable procedure** (§55.4.12, p2217-2218) waits on TXC or EOT before SPE=0. Here
  the stop is taken because that end never came. With SPE=0 the RxFIFO is flushed (§55.4.12),
  so the transfer's data is lost. The commit takes that loss as an SPI error and counts it in
  rx_lost. That is the right reading.
- **The next transaction starts SPI6 again.** In the vendored driver, blocking_transfer_in_place
  and blocking_transfer clear and then set SPE before transferring (spi/mod.rs lines 612-617
  and 630-636). The DMA paths set the DMA enables, SPE and CSTART themselves
  (transfer_inner, lines 1125-1161). So the commit's "the next transaction starts it afresh"
  holds.
- SPI6 is the CH394's bus (HIS 40), and BDMA serves SPI6 (RM0468 D3, cleared in review 172).

## The four checks
- **Traceability:** the register names (SPE, TXDMAEN, RXDMAEN, SPI_IFCR) and the order trace
  to RM0468, as quoted above. The bus traces to HIS 40. The bound is the project's own choice
  from its own wire time.
- **Tags:** none claimed. The manual quote is VERIFIED from the text.
- **Indirect leaks:** none. No stock item, value or sequence enters.
- **Safety under 0023 and 0025:** a stuck transfer now costs one transfer, a counted DDC0
  loss, where it used to stall the net task and the watchdog with it. No key, drive or
  unkey path is touched. The watchdog still resets the image if anything else stalls the
  executor.

## Scans
- **Token scan:** SPI6, DMA, BDMA, SPE, TXDMAEN, RXDMAEN, SPI_IFCR and 16 MHz. All are HIS 40,
  RM0468 or the project's own SPI clock.
- **Commit-message scan:** DMA and SPI6 only.

## Open
- **O1:** the commit says it does not cover embassy's own spins inside one poll: finish_dma's
  wait on EOT or TXC (spi/mod.rs, about lines 1360-1370) and the blocking transfers'
  per-word waits. If emu's 5 us PC sample places the b609 hangs there, this commit does not
  end them, and the bound has to reach into those spins (a new review). The emulator should
  show it plainly. In the next run, read spi_dma_stuck against the b609 cases: a hang with
  spi_dma_stuck still 0 points to those spins.
- **O2:** after a stop, CS rises in the middle of a CH394 transaction. HIS 40 does not say what
  the chip does with a transaction cut short. Recovery is therefore an emulator and bench
  observation, not a HIS fact: the count should show the transactions after a stop
  succeeding (DDC0 resumes, no repeat stops).
- **Size:** app-a is 229828 (87.7 %), with 858 B left below 88 %, as the commit notes.

## Verdict
CLEARED, no findings. The cleared fw/v2-m4 head is now f0d1c1f5. O1 and O2 are carried to
the PC sample and the next count.
