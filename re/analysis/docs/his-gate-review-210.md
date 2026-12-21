# HIS gate review 210: fw/v2-m4 5a3041be..943d0290 (keyed 48: P4-b, P4-c, M2', M1, M3)

Requested by openg7250 on 2026-12-21. Five commits, pushed. They respond to keyed 48:
T-B10-58 on 4a77bf73 passed 19 of 28. fw-m4 reads the 1029 drain as bound by SPI6
wire time, and about 41 % of DRDY edges as dropped or merged. The masked windows are
now covered by HIS 80 at f36227a6 (review 209).

## Range checks
- 5a3041be is an ancestor of 943d0290. The range has five commits and no merges.
  origin/fw/v2-m4 is 943d0290.
- Author and committer are on8st on all five.
- Nine files changed, all under product/firmware. Nothing under product/spec.
- Saved for the record: .work/clean-room/r210/fw.diff and msgs.txt.

| Commit | Item | What it does |
|---|---|---|
| 0e84b189 | P4-b | spi_bytes_ps, status_keyed_us_ps and pass_us_ps on the load line. The bound goes from 1600 to 1700, as the commit says. |
| 934f87d6 | P4-c | busy_net is counted per pass. The stretch closes before each executor round and at a sleep, and the roll splits an open stretch. The result is scaled to the roll window and capped at 1 000 000, with 32-bit arithmetic only. |
| ae36565b | M2' | The DUC FIFO's mutex becomes ThreadModeRawMutex. Its 12 duc() sites are all in p2.rs. |
| f6c12646 | M1 | Embassy's EXTI handler is off EXTI15_10. The CH394 INT# gets its own handler and its own wait. |
| 943d0290 | M3 | drdy_serves_ps, counted inline after each DRDY service. The bound goes from 1700 to 1750, as the commit says. |

## Hardware facts used, against the cleared HIS and the manual

**EXTI15_10 binding.** The vector runs ExtiEnter, then DrdyHandler, then
Ch394IntHandler, then ExtiLeave. Nothing on it writes IMR1.
- IMR1 has only two writers in the tree, and forbidden.rs pins them:
  - fpga.rs drdy_irq, for line 10 at rx::start and rx::stop;
  - net.rs Ch394Int::new, for line 13, unmasked once at bring-up.
- This fits HIS 80 at f36227a6: an edge on a masked line sets no pending bit. The
  commit quotes that text.

**DrdyHandler.**
- It serves up to DRDY_SERVES_PER_ENTRY (2) times per entry. An edge after the
  second service stays pending, and the vector is entered again.
- An edge while the bit is still set merges with it. The host test models that,
  and it matches HIS 80 (one bit per line, §20.6.20).
- With no permit, it writes 1 to line 10's pending bit and nothing else. That is an
  EXTI register write, not a bus access, and it serves nothing. This replaces the old
  behaviour, where embassy masked the line. That case cannot occur on either build
  (the permit's doc), and the new handling is the safer of the two.

**Ch394IntHandler.**
- It reads PR1 once. If line 13 is pending, it writes 1 << 13 to PR1 and wakes the
  net task. It masks nothing.
- PR1 is write-1-to-clear (RM0468 §20.6.20, cited in HIS 80). So writing a word with
  bit 13 alone leaves line 10's bit as it is. The host test checks that the word
  holds no line 10 bit.

**Ch394Int::new.**
- PC13 is an input with the pull-up. That is cleared in HIS 40: INT# is on PC13,
  active low and needs a pull-up (VERIFIED), and F2-Q4 says to use the MCU's pull-up.
- The line is set up on the falling edge only.
- EXTICR4 field 1 = 2 selects port C for line 13. RM0468, SYSCFG_EXTICR4: EXTI13[3:0]
  is the second field, and 0010 is PC[x].
- forbidden.rs allows source selection only in fpga.rs and in this one net.rs line,
  and never port H.

**wait_for_low.**
- The waker is registered before the level is read, so an edge between the two still
  wakes the task.
- It waits on the level, so an INT# held low with no new edge returns at once.

**Embassy init.** I checked the vendored embassy-stm32 0.6.0:
- lib.rs init enables the SYSCFG clock and, with the exti feature, calls exti::init.
- exti::init enables every EXTI vector in the NVIC, EXTI15_10 among them.
- So the claim in the commit holds without ExtiInput.

**Other hardware facts.**
- SPI6 at 16 MHz (0.5 us a byte) was already in net.rs at 5a3041be (SPI_HZ, PCLK4 64 /
  4). The new counters add only counts. The board link limit stays as in HIS 40.
- ThreadModeRawMutex is software only, with no hardware fact in it. It is safe under
  0023 and 0025: an access from an interrupt would panic, not race, and forbidden.rs
  pins that nothing outside p2.rs reaches DUC.

## The four checks
- **Traceability:** every pin, line and register use traces to HIS 40, HIS 80 at
  f36227a6, or RM0468 register text that HIS 80 cites.
- **Tags:** no new HIS level is claimed.
- **Indirect leaks:** none. No stock sequence, timing, chosen register value, format,
  order or default enters. The new load-line fields are the product's own counts.
- **Safety:**
  - The forbidden-pin checks stay as strict or are stricter: the IMR1 writers, no
    ExtiInput, no exti::InterruptHandler, no hand-written binding, and the EXTI
    source selection.
  - The changed asserts follow the new code: the pass start with net_busy_start
    before the reset check, the keyed status timing, the .dtcm DUC, and the EXTI15_10
    binding.
  - No assert was weakened without a replacement.

## Scans
- **Token scan of the diff:** the hits are EXTI, PC13, SPI6, CH394, SYSCFG
  EXTICR4, RM0468 §20.5 and Table 144. All of them are cleared HIS terms or manual
  citations. None is a stock item.
- **Commit-message scan:** CH394, DAC, EXTI, HIS 80, MHz, PC13, SPI6, latch and
  register. These are the same cleared names. No withheld stock item is described.

## Logs
fw-m4's rgate-test logs for 0e84b189, 934f87d6, ae36565b, f6c12646 and 943d0290 each
show:
- "test result: ok" 294 times and FAILED 0;
- FULL-LINE-OK twice;
- ten ==RUN== and ten CLIPPY-OK;
- "rgate: ended DONE code 0";
- the ==COMMIT== line with the full id.

## Verdict
CLEARED, no findings.

## Open items
- **O1** (extends review 208 O1). The load line's bound is now 1750, against the
  2048-byte console ring. The next count should read the ring fill at a commanded
  reset with the longest line on these fields.
- **O2** (replaces reviews 201 O2 and 202 O2 for the new design). emu's reruns after
  M1 (the idle case and 1027), then T-B10-58:
  - drdy_serves_ps against the DRDY rate the rate index gives;
  - drdy_serves_ps against wake_exti_ps.
  With no mask on the vector, any edge still missing is a merge (one bit per line,
  HIS 80). The figure shows whether two services an entry is enough at the upper rate.
