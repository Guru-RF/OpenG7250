# Emulator job — status

_Current state as of 2026-12-01 (emu/bench b18ff15). The A–E action list of the stock-firmware phase (19 to
24 Nov) is kept below, under "History", unchanged._

The emulator runs the open firmware's product images (fw/v2 and its work lines, and fw-m2's prep images for
uncounted trials) as a black box under tb's test bench, through the runner (`harness/g7250emu/product_run.py`,
`testlist_run.py`) and the lane scripts (`lane/`). Counted runs go through rgate on m5cmini as og7250-re; no
emulator run goes directly on a host any more.

## What is modelled now

The platform is Renode 1.17's STM32H7 base with the G7250 Main's deltas (`platforms/g7250_main.repl`) and these
models, each with its own document and a self-test on our own test firmware (`firmware-tests/bench`):

| Model | Code | Document |
| --- | --- | --- |
| Flash: erase and program timing, the error flags, ECC marks (flags and address; the bus fault on request), power cuts, the read log | `G7250FlashTiming.cs` | `docs/FLASH-model.md` |
| CH394 network chip (SPI6), with the runner's network bridge (UDP, MACRAW, DHCP server, hosts inside and outside the subnet) | `G7250Ch394.cs`, `benchnet.py` | `docs/CH394-model.md` |
| ADC1 with the sensor inputs; the PA bias DAC and its plant | `G7250Adc.cs`, `G7250PaPlant.cs` | `docs/ADC-model.md`, `docs/PA-plant-model.md` |
| Clock tree (timer kernel clocks, SysTick, core rate), DWT CYCCNT | `G7250Clocks.cs`, `G7250Dwt.cs` | `docs/CLOCKS-model.md` |
| IWDG1 and the RCC reset flags | `G7250Iwdg.cs` | `docs/IWDG-model.md` |
| PWR supply configuration and its lock, DBGMCU | `G7250Pwr.cs`, `G7250Dbgmcu.cs` | `docs/PWR-model.md`, `docs/DBGMCU-model.md` |
| DMA1/2 with DMAMUX1, BDMA, MDMA | `G7250Dma.cs`, `G7250Bdma.cs`, `G7250Mdma.cs` | `docs/DMA-model.md`, `docs/BDMA-model.md`, `docs/MDMA-model.md` |
| SPI (timed SPI6 for the CH394), USART, timers | `G7250Spi.cs`, `G7250Usart.cs`, `G7250Tim.cs` | `docs/SPI-model.md`, `docs/USART-model.md` |
| GPIOE with the RF FPGA on its pins (HIS 80) | `G7250Gpioe.cs` | `platforms/g7250_main_fpga_his.repl` |
| I2C slaves (EEPROM, PMIC, clock generator, codec) | `G7250Slaves.cs` | `models/README.md` |
| The bench agent: hw.observe, hw.trace, fault injection, time control | `G7250BenchAgent.cs` | `docs/PRODUCT-RUNNER.md` |
| A DMA request source for the DMA self-test only (test scaffolding, never in a product boot) | `G7250BenchReq.cs` | `docs/DMA-model.md` |

The bench reaches all of it through the endpoint (format `g7250-endpoint` minor 12) and 71 fixtures (72 where the runner knows the log ring, G7250_LOG_RING, as in product runs: log.corrupt):
hw.observe, hw.trace, hw.input, ctrl.set, time.scale, eth.frame, model.state, model.poweron, model.timebase, net.broadcast, net.hosts, net.outside,
power.cycle, power.cut, reset.wdt, link.set, the dhcp.* calls, net.endpoint, net.log, key.log, cw.log, rf.log, eth.log,
arp.peer, ip.conflict, net.inject, duc.feed, duc.fifo, bus.load, time.wait, sock.log, gpio.force, dac.force, time.advance, console.log, vendor.install, ch394.mac, icmp.unreach,
flash.log, flash.timing, flash.fault, flash.ecc (with bus_fault), slot.corrupt, ch394.silent, macraw.fail,
flash.dump, flash.fill, reset.flags, cpu.fault (with on_write and next_boot), cpu.stall (thread or one handler held; 2026-12-22), cpu.timebase (the DWT cycle counter held from a time, only on the read-fixed model; 2026-12-30), adc.stall (one sensor conversion that never ends, once or sticky, kept over a reset if asked; 2026-12-30), hw.pcgap (the longest gap between two hits of one code address, keyed or not; 2026-12-30), ram.cut, rx.signal, sensor.raw, fpga.frame, fpga.rx, supply.sim, sensor.set, pa_dac.fail, rx.overrun, rx.late, rf_off.fail and
store.map. `docs/FIXTURES.md` gives each call's arguments, answer, refusals and limits in bench-interface
text; `docs/PRODUCT-RUNNER.md` has the runner's side. For an uncounted trial of
proposed decisions the endpoint also gives `emulator.proposed` and, when the run is told, `emulator.build_pwr2`; for
fw's measurement image (its BUILD.txt's marker line) `emulator.measurement_build`; the build's P-RF-3 mode as
`emulator.build_prf3` (BUILD.txt's `build_prf3:` line, else `G7250_BUILD_PRF3`).

Self-checks: `tests/baseline/m1_smoke.sh` runs 81 steps, the checks without an emulator and the fakebench
self-tests (94 T-EMU tests, `tests/fakebench`) on our own test firmware.

## Not modelled (the run notes and each model's "Not modelled" section)

The gaps every run's `notes` carry:

- The bus fault of a double ECC read: delivered only where the bench marks the word with `flash.ecc
  {bus_fault: true}` (since 2026-12-01; source ST RM0468, a public reference, not checked on this unit). Then
  there is no BFAR, and the data still reads as stored. ECC errors of the retained RAM are not modelled.
- The CH394's own ARP in UDP mode: SEND delivers at once, with no ARP on the link (`docs/CH394-model.md`).
- The cpu.fault stub memory at 0x0FFF0000: since 2026-12-01 mapped only for a test that needs cpu.fault or (since 2026-12-22) cpu.stall.

What the emulator cannot give the bench, so the tests that need it skip or are blocked:

- A DDC0 stream: the image offers no DDC0 until the FPGA receive values are measured (P-RX-2). T-B5-08, T-B5-18
  and T-B11-07 need it (with tb: the DDC0 parts skipped where the target does not stream).
- Anything that needs the radio itself (target needs-radio), and the measurements the blocked tests wait for
  (P-RF, P-PWR, P-SEN, P-TIM, P-RX).

Per model, each document's "Not modelled" section has the rest; the main ones:

- Flash: PGSERR on a write without PG, write-buffer rules beyond Renode's, the word programming duration.
- ADC: conversion time from the sampling time, external triggers, injected conversions, ADC2 and ADC3.
- DMA, MDMA, BDMA: transfer timing (every beat instant), priorities, error conditions.
- USART and untimed SPI: baud-rate timing, overrun, the error and special modes.
- Clocks: switching delays, PLL2 and PLL3. IWDG: option-byte start, freeze, IWDG2.
- PWR: voltage levels and timing, low-power modes.
- EXTI (Renode's own STM32H7_EXTI): a write to SWIER sets no pending bit, the event masks (EMR) are not modelled.
  Since 2026-12-05 every pin's input edge reaches SYSCFG and EXTI: Renode's base wired the pins of its timer
  alternate-function block to the timers only (`platforms/g7250_main.repl` restores SYSCFG; T-EMU-66).

## How a counted run goes (since 2026-12-01)

- Two parts, both through rgate on m5cmini:
  - the quiet part: the timing tests (lane/timing_tests.json v9, 10 tests), --quiet host, at most 15 minutes a
    run and 60 a day;
  - the soft part: everything else as a plain job on 3 or 4 lanes, with the soft spoil rule (a test is repeated
    only on an error, a crash, or a verdict that moved against the previous counted run, under load).
- The image is imported with `lane/take_images.py` from its own SHA256SUMS only.
- The list comes from `lane/mklist.py`. It adds the bench's tests that aren't catalogue rows yet (t_emu_a3 and
  t_emu_b10) and the needs fixed_ports and cpu.fault.
- The bench may be a pushed tb/v1.1 commit, or for a trial a local tb/proposed commit sent as a git bundle.
- Every run's run-info.json names the bench, the emulator commit, the image and the lane. quiet_watch flags a
  quiet part's host-clock times more than 10 % over the host runs' maximum.

## Counted-run history

Accepted totals as the coordinating session counted them; the status matrix (Guru-RF/OpenG7250#5) is the record.

| Image (fw) | Date | Bench (tb) | Emulator | Result |
| --- | --- | --- | --- | --- |
| 622f00c | 2026-11-30 to 12-01 | ae43b50 | 1623594 | quiet part 13 of 13 pass; the soft part was repeated (softb) under the then lane rules |
| 5223767 | 2026-12-01 | ee60839 | 807ffd6 | quiet 14 of 14 pass; soft part merged here 125 pass, 1 fail (T-A3-62), 1 error (T-A1-46), repeats under the spoil rule; the reference for the trials |
| 65ea289 | 2026-12-01 | 7fec8e4 | 54435d3 | counted: 140 pass, 0 fail (quiet 14 of 14, soft 126 pass) |
| c6e9103 (fw/v2-m1) | 2026-12-01 | 70476ff | 0ef74d7 | counted: 140 pass, 0 fail of 191 (quiet 14 of 14, soft 126 pass, 0 moves against 65ea289) |
| bf268ba | 2026-12-01 to 12-02 | b1ed63c | 2f756a1 | soft: 132 pass, 4 fail after the T-A1-85 repeat (passed alone; the first fail was load). The 4 are bench and spec items, none a firmware finding yet: T-B11-12 (link-local, with tb and spec), T-B5-08, -18 and T-B11-07 (DDC0, with tb). Quiet part queued for 2026-12-02 06:00 |

Uncounted trials of the proposed decisions (fw-m2's prep images, tb/proposed):

- First trial, 698cf40 on b9b0d95: 21 failures. Cause: the endpoint's model.proposed block made the bench take
  the emulator for a reference model, so it counted radio-time waits in host time. Fixed in ed2e14e
  (emulator.proposed).
- Second, cf68279 on 337816a: the 21 gone (17 pass, 2 skip, 1 blocked, T-A1-96 the bench's item).
- Third, 26a19e0 on 09476f4: running.

## Open items

- DDC0 for the RX tests: waits for P-RX-2's FPGA receive values; until then the DDC0 parts skip.
- tb's t_atu.read hold (tb/v1.1 91fc5f3): to be shown under real load by the third trial's T-A3-38.
- Hardware-only questions stay in his/90-needs-hardware.md; the emulator cannot answer them.

## Not in scope (policy)

No decryption; no push, PR or mail without an explicit go. Image hashes and stock paths stay in local.config,
never in git or a report. Product images run only on a committed emulator.

---

# History: the A–E action list (19 to 24 Nov, stock firmware)

Status of the A–E action list after the C#-peripheral unlock (runtime-compiled
custom slaves register when referenced by fully-qualified type name; inherited
C# models can be swapped via `sysbus Unregister`). ✅ done · ◐ partial · ⏳ later.

### A. Main boot to the superloop — ✅ DONE (M1, superloop 2026-11-20)
Test A now requires the superloop (see "Update 2026-11-20"); the milestones
below are kept as A1–A4. Boots `System started` → AXP PSU → EEPROM → VersaClock → LAN default IP
192.168.3.199:50001 → codec → TRX RX-mode → service loop; 60 s VT, no hang.
A1 PWR 0x08 ready ✅ · A2 chain chased ✅ · A3 FPGA errors tolerated (→ D2) ·
A4 60 s no hang ✅ · A5 A1.12 default IP ✅. (docs/M1-status.md,
tests/baseline/boot_milestone.sh.)

### B. Realistic I/O — ✅ DONE (B1 + B2)
- B1 ✅ functional EEPROM (models/csharp/G7250Slaves.cs `G7250Eeprom24C`,
  compiled in at runtime): the Main logs "[OK] Settings data successfully loaded
  from EEPROM". Wired by default (g7250_main_i2c1_func.repl).
- B2 ✅ functional CH394 (`G7250Ch394`, ISPIPeripheral) on spi6 with its CS#
  (PG15) wired so W5500 register frames are delimited by the chip-select edge.
  The model logs **"source IP set to 192.168.3.199"** when the firmware programs
  SIPR — the chip-side A1.12 confirmation. Wired into m1_run by default.

### C. Control boot — ✅ DONE (M2/C2)
Boots through SLIP client, AIC3204 codec, FatFS mount attempt, **GT911 touch at
0x14**, all service timers, then — via the `G7250LtdcStub` CDSR VSYNC shim
swapped in for the headless-silent C# LTDC — PAST the display wait into its
**GUI service loop** (DMA2D rendering + panel GPIO + SDMMC + input), verdict
"running". The SDMMC IntStatus polling is the normal no-card path (no SD card
inserted is a valid real state); it does not block the GUI loop. CLOSED.
(docs/M2-control-status.md.)

### D. Two machines — ✅ D1, ✅ D2a, ◐ D2b known-fail (see Open items)
- D1 ✅ harness: harness/g7250emu/slip_run.py boots both MCUs in one emulation,
  wires USART2↔USART2 through a UART hub, and SLIP bytes (0xC0-delimited) are
  transmitted over the link. RX on the real firmware is by circular DMA1 S3 (by
  design), so it is not register-visible to the access log — that is a property
  of the observe tool, not of the link; the SLIP harness itself is complete. CLOSED.
- D2 ✅ FPGA fused model: models/csharp/G7250Gpioe.cs (`G7250GpioeFpga`) is a
  from-scratch GPIOE port that also answers the bit-banged FPGA bus internally
  (D0-7/CMD/STB on PE0-9, DRDY on PE10 via a managed thread). Handles the loopback
  bus-test (cmd 0x00), the version read (0x08 -> 1.0.0) and DRDY-paced 24-bit RX
  I/Q. The stock Main now logs "Check FPGA BUS... Check complete!" with ZERO FPGA
  bus errors and reaches RX mode. Wired as `m1_run.py --fpga`; regression
  tests/baseline/fpga_boot.sh. Root-cause of the long struggle: a BSRR set/reset
  ordering bug (SET must win) + classify_tail mis-reading the DRDY EXTI servicing
  as a poll-hang; both fixed.

### E. Finishing / hardening
- E1 ✅ dual-signal hang verdict (MMIO poll-hang + executed-frozen WFI idle).
- E2 ✅ PW-1 emulator confirmation (r0_confirm.py): Main matches the prediction.
- E3 ✅ boot-milestone regression (tests/baseline/boot_milestone.sh).
  It runs until all 7 milestones are seen, then 10 s more (`m1_run.py --until-milestones`);
  120 s is the hard limit, so a hang still fails. It prints each milestone's wall time and the
  margin, and keeps the step's files (log gzipped) in `.private/m1/boot-runs/<UTC>`. Until
  2026-11-24 it had a fixed 35 s budget, which a slower host could run out of at a clean load.
- E4 ✅ HIS started, then as the separate `g7250-his` repo (historical; now
  `his/` in the umbrella, PR #4): README (role +
  clean-room process) and HIS sections 00–80 populated from the emulator-proven
  behaviour + public RE (reset/clock, power, I2C, ethernet, audio, display/input,
  SLIP interlink, RF/FPGA), behaviour-only with evidence cited. All eight HIS
  sections written (not a stub). CLOSED.

### Update 2026-11-20 (after emu-v1)
- A now means the superloop: with the MDMA model and the PA bias plant
  (docs/MDMA-model.md, docs/PA-plant-model.md) the stock Main completes its bias
  trim and reaches its superloop. Test: harness/g7250emu/superloop_run.py
  ("Init Radio Server" plus >= 128 IWDG refreshes after it). The earlier A check
  only reached "Start RX mode", which comes before the FPGA init.
- D2 is split: D2a FPGA boot bus check (normal check, tests/baseline/fpga_boot.sh)
  and D2b FPGA runtime health (known failure, see below). acceptance_ae.sh ends
  with "ALL PASS (with 1 known failure(s))".
- USART2 RX shim (docs/USART2-RX-shim.md): the Main receives SLIP bytes from a
  socket terminal and applies every settings image.
- HIS-02 probe (harness/g7250emu/fpga_nco_probe.py), run 5 with the shim: the
  three tuning words of the FPGA 0x01 frame told apart (RE note
  re/analysis/docs/his-02-nco-probe.md). The HIS (his/, PR #4) is cleared at
  9d10e72 by gate review 5.
- PR #1 scaffold merged into emu/integrate; tools/leak-check.sh passes.
- Historical repository names marked; see docs/REPO_LAYOUT.md, "Historical
  names".

### Update 2026-11-21 (product test bench, branch emu/bench)
- Step 1a: generic DMA1/DMA2 with circular mode (docs/DMA-model.md) for every
  Main run. Step 1b: Renode's DMAMUX1 kept, routing verified by own self-test.
- Step 1e: generic USART2 with DMA requests (docs/USART-model.md); the RX ring
  shim is removed. The HIS-02 probe applies its settings through the real path
  (same word roles as run 5); D1 now shows the Main receiving.
- Step 1c: generic ADC1 (docs/ADC-model.md) for bench and product runs.
- Step 2 (PA): the PA plant works at bus and pin level and drives the ADC1
  inputs; the stock metering feed into a fixed RAM buffer is removed. The stock
  Main still trims all three bias stages and reaches its superloop.
- Step 1d: generic MDMA. Step 2 (FPGA): GPIOE + FPGA from his/80 only.
- Step 3: product runner against g7250-testlist v1.3 (docs/PRODUCT-RUNNER.md):
  CH394 with UDP sockets and a network bridge (address mapping, pcapng), bench
  agent (hw.observe, hw.trace, hw.input), power.cycle, ctrl.set; self-check with
  a stand-in bench in m1_smoke [7]. Found: SPI6 data by BDMA is not delivered
  (step 1g).
- Runner skeleton harness/g7250emu/product_run.py and own self-test programs in
  firmware-tests/bench (smoke, dma_test, usart_test, adc_test), run in m1_smoke [6].

### Open items (PR #3, before leaving draft)
- **D2b FPGA runtime health — KNOWN-FAIL.** In the superloop the firmware's
  runtime health check logs "[ERR] FPGA bus error" (first RX sample unchanged)
  and "FPGA buffer underrun" (unconsumed RX block). Cause: the fused FPGA model
  delivers counter data, not realistic RX I/Q at the right block rate.
  acceptance_ae.sh reports it as KFAIL with the counts, without failing the run,
  and as XPASS if it passes. It becomes a normal check once the model delivers
  realistic RX data.
- ~~USART2 RX on the Main~~: closed by step 1e (generic USART2 + DMA); D1 now
  shows the Main receiving.
- **Hardware-only questions.** Real bias codes and plant values, the ADC scan
  rate, what the FPGA does with the tuning words, TX/XIT behaviour, and the items
  in his/90-needs-hardware.md cannot be answered in the emulator.

### Not in scope (policy)
No decryption; no push/PR/mail without an explicit go from the repository owner
(umbrella AGENTS.md rule 4). Decrypted images stay outside any repo; the
manifest hash stays local/untracked.
