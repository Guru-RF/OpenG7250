# HIS gate review 174

- Range: fw/v2-m4 60ba7743..e69e873d (one commit, no merges). 60ba7743 is an ancestor of e69e873d.
- The change is item 3, design A of review 172, with C1 and C2.
- Cleared HIS base: his/next 40d38eb1.
- Verdict:
  - **The code is CLEARED.** C1 and C2 are met in code. Cleared fw/v2-m4 head e69e873d, for the emulator.
  - **One finding, F1**, is in docs/ddc0-bring-up.md section 8, the radio item. It must be fixed before section 8 is used on the radio. It does not block the emulator count or the images.

## Logs

- e69e873d has the same tree as 4a6793c5: both are b9a0555f..., checked in fw-m4's repo.
- fw-m4's rgate-test-4a6793c5.log has:
  - "test result: ok" ×285 and "test result: FAILED" ×0;
  - FULL-LINE-OK;
  - "rgate: ended DONE code 0";
  - "==COMMIT== 4a6793c5...";
  - "rgate-job: og7250 at 4a6793c5".
- A full line on another commit with the same tree counts for e69e873d.

## The bus side (review 172's core)

### Driver (crates/ch394)

- `udp_recv_start` repeats `udp_recv_tail`'s steps up to the data, in the same order:
  - RX_RSR read twice (stable);
  - the IR_RECV clear;
  - the RX_RD read;
  - the 8-byte header;
  - the data's command header (address and read control, as `read` sends it), then `start_read`.
- `RecvPending::finish` does the data, then the RX_RD write (data_at + len, with the 16-bit wrap), then RECV, which is how `udp_recv_tail` ends.
- `RecvPending` holds `&mut Ch394`, so no other chip call compiles before `finish`.
- Dropping it unfinished calls `abort_read`. RX_RD is not moved and RECV is not issued, so the datagram stays in the chip.
- No new register, command or format is used. All come from HIS 40 and the CH394 datasheet, already in the driver.

### Board (CsDevice in net.rs)

`start_read` puts on the wire the same bytes, in the same framing, as the existing `transaction` path:

| Step | `transaction` | `start_read` |
|---|---|---|
| Before | finish_write | finish_write |
| Errors | SPI6 error flags cleared | the same |
| CS# | low | low |
| Header | 3 bytes by the CPU (`transfer_in_place`) | the same |
| Data | the read buffer zero-filled, full duplex by BDMA through SPI6_DMA | the same |
| End | `close` flushes the bus and raises CS# | the same; only the time the end is waited for moves |

- Reads that are short or longer than DMA_BUF go through the default `finish_read`, which is that same transaction at once.
- A kept read that another transaction ends first becomes `Lost`, and its finish fails. The datagram then stays in the chip. That cannot happen while `RecvPending` holds the driver.

### Tests

- ch394 tests/model.rs compares the transcript with `udp_recv`'s at six length sets and four RX_RD values, including 0xFFF0 and 0xFA00 across the wrap. It compares every transaction's header, the write bytes and the read lengths, plus the data and the socket registers.
- The model device uses the default `DeferredRead`. So the test covers the driver's order. CsDevice's equivalence is shown by reading the code, as in the table above.
- An unfinished receive leaves the datagram in the chip, and the test reads it again whole.

### One difference from the design note (not a defect)

- The design described two SRAM4 buffers. The code uses the one SPI6_DMA buffer in SRAM4 plus `DucHeld.data` in normal RAM, with a copy out in `finish_read`.
- BDMA still writes only to SRAM4 (RM0468). The handling reads `held.data`, which the DMA never touches, so the two never alias.
- The cost is the copy out, which the design had hoped to save. This is a performance matter only.

## C1: met in code

- net.rs, in the window, cites the longer time before RX_RD and RECV as "not bounded by HIS 40 or the datasheet … MEDIUM, an absent bound", and docs/ddc0-bring-up.md does the same. Neither cites HIS 40 for it.
- docs/ddc0-bring-up.md section 8 is the radio item. It compares against the switch-back image.
- The switch back is the build feature `duc-read-blocking` (`DUC_READ_OVERLAP`). build.sh builds `out/test/g7250-duc-blocking.elf` and the app-a elf, both sealed as test images.
- The radio item itself has F1, below.

## C2: met

The layout guards (forbidden.rs) check:

1. **Who names the chip bus.** SPI6, PG12–PG15, BDMA, CsDevice, Ch394, g7250_ch394, Chip, SPI6_DMA and DEFERRED appear only in net.rs, p2.rs and main.rs's hand-over to `net::run`, which runs on the thread-mode executor.
   - The check reads board/app/src and board/common/src. Neither has subfolders, so a flat read covers them.
   - Outside the vendored embassy, a repo-wide grep finds these names only in those three files and the linker scripts.
2. **The interrupt executor.** SAFETY_EXECUTOR (CEC, the only `#[interrupt]`) spawns only `tx_path`, which names none of them.
3. **Interrupt bindings.** net.rs binds only BDMA_CH0 and BDMA_CH1's own embassy handlers, and EXTI15_10: the DRDY service, HIS 80's PE10, plus embassy's waker. rx.rs and fpga.rs name none of the guarded names.
4. **The window.** Between `udp_recv_start` and `finish` the code names no `chip`. It handles only through `handle_cpu` and `duc_iq_cpu`. `duc_iq` is checked to be exactly `duc_iq_cpu` and then the notice.
5. **The held buffer.** Only `finish` writes it, after its datagram was handled, and `hold` fills it. Both sleeps and every non-overlapped 1029 read flush it first.

These guards show that no ISR and no other executor reaches SPI6, its BDMA channels or PG15 while a read is open.

## F1 (finding, docs): section 8 keys the radio in a checklist that says TX stays off

- docs/ddc0-bring-up.md opens with "TX stays off throughout. Nothing here keys the radio."
- Section 8 asks for a test keyed with the owner's DUC I&Q at 192 kS/s for at least a minute, and to watch "the RF output". It names no load, no drive limit and no keying rules.
- Under 0023 and 0025, a keyed radio test needs its safe conditions stated where the test is written:
  - a dummy load on the transmit port, or the HackRF behind the rated 60 dB, 50 Ω attenuator, which counts as a dummy load;
  - the keyed build and its arming;
  - a low drive, and the limits in force.
- As written, someone reading the checklist's opening line could run section 8 without a load.
- Fix, either:
  - move section 8 to the keyed radio-day checklist, where those conditions already stand; or
  - change the opening line, and give section 8 its own preconditions: a dummy load or the attenuated HackRF on the transmit port, the other port on a dummy load, low drive, the safety limits in force, and the keyed image only.
- The code is unaffected. The emulator count and the images may go ahead.

## Other points

- The order of chip actions moves as review 172 noted: a foreign source's old-owner notice now comes after the next read. This is a product matter, not a HIS one.
- `finish_read` and `abort_read` wait for the BDMA with no bound, as the existing `finish_write` does. A transfer that never ends stalls the net task until the watchdog fires. This is not new and not a HIS matter; noted only.
- No stock-firmware sequence, timing or value is used. 16 MHz, 722 µs and the step costs are our own fw on the emulator.

## Scans

- The token scan of `git diff 60ba7743 e69e873d` gives 49 lines.
- All of them are names already cleared:
  - SPI6, PG12–PG15 and CH394 or Ch394 (HIS 40);
  - BDMA, SPI6_DMA and the SPI6 error flags (RM0468);
  - EXTI15_10 (HIS 80's PE10);
  - RX_RSR, RX_RD and RECV (the CH394 register map).
- 0x0700, 0xFA00 and 0xFFF0 are RX_RD test values.
- The commit-message scan hits the same names.
- No crystal, clock or EEPROM content, and no local paths.

## Safety (0023, 0025)

- The code changes no safety path. The safety tick, end_if_link_down and the limits of review 171 are unchanged.
- The interrupt executor runs only `tx_path`, as before.
- F1 is the safety point of this review, in the radio docs.

## Addendum: F1 fix, fw/v2-m4 e69e873d..e73170ed

- Range: one commit, no merges, docs only. It changes only product/firmware/docs/ddc0-bring-up.md. e69e873d is an ancestor of e73170ed.
- Verdict: **CLEARED, F1 CLOSED.** Cleared fw/v2-m4 head e73170ed.

### The opening line

It now reads: "TX stays off throughout sections 0 to 7 and 9: none of them keys the radio. Section 8 is the one keyed check and has its own preconditions; skip it unless every one of them holds."

This removes the contradiction.

### Section 8's preconditions

Section 8 now opens with "This section keys the radio", the rule to stop at once (release PTT, end the session) if any precondition stops holding, and five preconditions:

1. ON8ST's go for keying on the radio, for that session, before the first key.
2. A dummy load rated for full power, or the HackRF only behind the rated 60 dB attenuator. Never an antenna, and never the HackRF without the attenuator.
3. Low drive, and a low-level test signal.
4. The limits in force: Table A3-2's TX limits (`tx` bit 4), the keyed timeout at its default or shorter, and the SWR and forward-power limits not disabled.
5. A keyed image only: a release, or the measurement build of docs/radio-day-build.md (which exists at e73170ed), with or without duc-read-blocking. Never an emulator image on the radio.

The measurement line now refers to the preconditions, and the test signal is at low level.

### Assessment

- This meets what F1 asked: a dummy load or the attenuated HackRF, low drive, the limits in force, and the keyed image only.
- It adds the explicit go and the stop rule, in line with 0023 and 0025.

### Scans

- The token scan of the diff: no hits.
- The commit-message scan: no hits.
