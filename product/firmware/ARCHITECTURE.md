# Architecture of the G7250 main firmware, r1.0

This page is the map of the code: what each part does, where it runs, and which spec sections
it answers to. The spec (`product/spec/`, branch `spec/draft`) is the contract. Hardware facts
come from the cleared HIS, cited as [HIS] HIS *n*. Flash layout and boot are in more detail in
`docs/memory-layout.md`. How the image is built and checked is in `README.md` and `build.sh`.

## 1. Shape

Two images run on the STM32H725 of the Main, one after the other:

- the **boot stage**, in sector 1 at 0x08020000, where the vendor bootloader starts an
  application ([HIS] HIS 10);
- the **application**, in slot A (sectors 2-3) or slot B (sectors 4-5), started by the boot
  stage. The same source is linked once per slot (`--features slot-b`).

The code is in three layers:

| Layer | Path | Runs on | What it holds |
|---|---|---|---|
| Rules | `crates/*` | host tests and MCU | every decision the spec asks for, as plain Rust with no register access: protocol, session, register map, safety core, store, update. `no_std`, no allocation; tested with `cargo test` |
| Board support | `board/common` | MCU | raw-register code shared by both images (`stm32-metapac`, no HAL): safe state, watchdog, flash, reset flags, kept RAM, unexpected stop, console |
| Images | `board/boot`, `board/app` | MCU | the two programs: they read the hardware, call the rules, and write the results back |

The rule for new code: a decision goes into a crate with a host test. The board code only moves
values between registers and those crates.

## 2. Crates

| Crate | Modules | Spec |
|---|---|---|
| `layout` | flash map and `FlashGuard` (who may write which sector), read-only EEPROM guard, image header and seal, CRC-32, the boot stage's slot choice (`select`) | [HIS] HIS 10, HIS 15 rules 1-5; 0028 Decision 3; A1.8 U-5, U-6 |
| `store` | the store in sectors 6 and 7, used in turn: append-only records of whole flash words, compaction into the other sector, power-safe at every word | A1.6 (configuration), A1.10 (secret), A1.12 (calibration set), A1.8 (boot record, staging); 0069, 0072, 0104 |
| `update` | `stage` (UPDATE_BEGIN, blocks, UPDATE_VERIFY, activation), `image` (the one image check for a verify and for a start), `boot` (the boot record, trial, confirmation, rollback), `trial` (trial times) | A1.8 U-1 to U-10; Table M-1, M-4; 0043, 0044, 0067 |
| `proto` | management framing, commands, status, authentication, payloads (`mgmt`), discovery, DHCP and IPv4 link-local messages, network configuration, rate limits; the host ends for `g7250ctl` | A1.3, A1.4, A1.10, A1.11, Annex M; B3; B11.14; 0037 |
| `radio` | session and ownership (`session`), register map (`regmap`), capability record (`record`), stream status (`stream`), DDC0 packets (`ddc`), wideband (`wideband`), DUC FIFO (`duc_fifo`), sequence gaps (`gaps`), telemetry words (`telemetry`), calibration values in use and the Table P-1 encodings checked in `SET_CALIBRATION` (`calset`; 0094 (b), 0095, 0106), the RX front end on level 1: the step attenuator from byte 1443 and register group 6, both once P-RF-4 is set (`frontend`; 0101), DHCP client state (`dhcp_client`), the management server (`mgmt`, with `mgmt/write`, `mgmt/update`) | B2, B4, B5, B6, B8, B9, B10.7, B11; A1.5-A1.12; A2.2-A2.4; 0098-0101, 0103, 0105, 0106, 0110, 0111 |
| `safety` | the safety core: safe-state table, transmit gate and arm (`tx`), key path (`keypath`), the drive cap and its map (`drive`; 0085, 0086), keyer and DUC settings (`cw`), stale High Priority filter (`hp_order`), limits (`limits`), faults and counters (`fault`, `counters`), TX path check (`txpath`), kept RAM and log ring (`kept`, `logring`), reset flags (`reset`), FPGA bus gate (`fpga_gate`), supply configuration (`supply`), time over flash work (`timekeep`), tolerant reads (`tolerant`), P-RX-2 frame (`rx_frame`) | A3 (all), A2.5, B10.1-B10.10, B11.6a, A1.7; 0007, 0032, 0045, 0066, 0075, 0078, 0084-0091, 0105, 0107, 0108, 0112 |
| `ch394` | the CH394 Ethernet controller (registers as the W5500's, by our comparison; CH394DS1 does not name the W5500), UDP sockets | [HIS] HIS 40 |

Two gates are compile-time data in `safety`, and the board cannot open them by itself:

- **TX**: `tx::MEASURED` is not complete for TX, so no `KeyPermit` can exist and every TX request
  is answered `NOT_CALIBRATED` (ON8ST, 2026-11-20; record `tx` bit 4 = 0). `BoardRf::key` in
  `board/app/src/main.rs` keys nothing, and a compile-time assertion stops a calibrated build
  until the A3.9a key sequence is written. Under 0094 (b) a stored set holds the unit values only;
  the board values are built in, and this build holds none yet. The run-time path (0115 (a)) is
  M4's (`docs/m4-plan.md`).
- **The measurement build** (0105, 0112): the cargo feature `measurement` (app, `safety`,
  `radio`) lets the arm use a provisional calibration while the operator's measurement flag is
  set (`SET_MEASUREMENT_FLAG`), with the provisional limits and a 30 s TX time
  (`board/app/src/measurement.rs`). No image in `out/` sets it, and a release holds none of its
  code: `build.sh` runs its host tests and builds it as a check only.
- **FPGA bus**: `fpga_gate` keeps the bus on GPIOE closed until its timing is cleared ([HIS] HIS
  80). DDC0 samples (B6) need it, so `STREAM_STATUS` reports DDC0 as not running.

## 3. Boot stage (`board/boot`)

Once per start, in this order (0028 Decision 3; 0045):

1. `__pre_init`: the RF safe state ([HIS] HIS 85) within 20 µs of the first instruction.
   `board/check-safe-margin.py` bounds the path's cycles in each ELF.
2. What the previous stage left (`start_state`), the reset flags, read once and cleared
   (`reset`; A1.7; 0068), and the commanded-reset word, read and cleared.
3. Clocks on HSI, the console, the log ring opened (A1.7), and the evidence of the last run
   judged: a commanded reset or an unexpected stop (`kept::unexpected_stop`; A3.6; 0075, 0078).
4. The core supply configured once (`supply`; [HIS] HIS 10), then the independent watchdog
   started (`wdg`).
5. The slot choice: each slot's image check (`update::image`), then the boot record
   (`update::boot::boot_stage`): the active slot, a trial with its one attempt used before the
   jump, or a rollback (A1.8 U-5, U-6). The boot stage writes only the boot record, as
   `Writer::BootStage`.
6. The handover in kept RAM (reset flags, TX path state, unexpected stop; `persist`), then the
   jump.

It is never updated over the network (0008 U-7), and it never writes sector 0, the option bytes,
the EEPROM or the Backup SRAM ([HIS] HIS 15).

## 4. Application (`board/app`)

### Start (`main.rs`)

Safe state again, the DDC0 ring zeroed (`rx::clear_dtcm`), the handover taken, the kept counters
read once and cached (`persist::start`; A3.5 "Counters"), this reset counted, the supply checked
before the HAL init, the HAL, the TX path check started, `WDT_RESET_AT_START` entered if the
start calls for it (`reset::Flags::wdt_reset_at_start`; A3.5; 0078), the watchdog, the store
opened (`nv`), the boot counter, and then the tasks. A trial image confirms itself after its
trial time, or restarts into the previous image when not confirmed 60 s after its start
(`update.rs`; A1.8 U-6; 0044).

### Tasks

| Task | Executor | Does | Spec |
|---|---|---|---|
| `tx_path` | interrupt executor on CEC, priority 6 | the TX path check every 5 ms while no transmission is keyed (the arm opens nothing) and no key or unkey sequence has a pin out (`safe::tx_check_paused`): the TX-side outputs against the safe state, a mismatch held over its hold time is a fault | A3.6b; 0066, 0088 |
| `watchdog` | thread | every 250 ms: checks the safety pins other than the TX path's against the safe state, leaving out the key sequence's own pins only while the TX path check is paused (re-applied and a class 2 fault if not held), then feeds IWDG1, so a stalled executor resets the MCU | A3.5, A3.6; [HIS] HIS 10, HIS 85 |
| `net::run` | thread | the one network task: CH394 on SPI6 with DMA, DHCP or link-local address, the sockets of Table B2-1, discovery and Set IP on 1024, the P2 session and C&C packets (1024-1027), the register map (7250), the management channel (7251), DUC I&Q (1029), DDC0 and wideband out, the High Priority status packet, telemetry | A1.2-A1.12, B2-B11 |
| `console_pump` | thread | moves buffered console output into the USART1 FIFO; no periodic wake while nothing is printed | [HIS] HIS 90 |

Interrupts besides the executors: SPI6 DMA (BDMA, SRAM4 buffers) and the CH394 INT# line (EXTI).
The DRDY interrupt of the DDC0 ring (`rx.rs`) stays disabled while the FPGA bus gate is closed.

### The network loop (`net.rs`, `p2.rs`)

`net::run` keeps its state in a static (`once.rs`), not in its future. Each pass reads the
sockets in the order of `session::P2_PASS`, so that port 1027 is read at least every 2 ms
(0054; `GapMeter`, `hp_gap_max_us` in `GET_STATS`). `p2.rs` is the board end of P2: it parses
each C&C packet through `session` (B5) and the key path (`safety::keypath`), answers the register
map (`radio::regmap`), builds the capability record (B4) and pushes `TX_STATE`, `TX_ARM_STATE`
and `STREAM_STATUS` on change. A short C&C packet is discarded before anything acts on it
(B11.3); a stale High Priority packet goes only to the key path's order filter (B11.6a).

The management server (`radio::mgmt`) decides and answers; what touches the hardware it returns
as effects (a store write, a restart, an update step), which the network task carries out
(`mgmt_init.rs`, `nv.rs`, `update.rs`). Flash work stops the 2 ms rule for its own time and
restarts the gap meter after it.

## 5. Update path

| Step | Code | Power cut there (U-5, U-6) |
|---|---|---|
| `UPDATE_BEGIN`, blocks, `UPDATE_VERIFY` | `update::stage` on the other slot only (`FlashGuard`, `Writer::Application`); the staging mark in the store | the running image is never written; the old image starts; a new update starts from scratch |
| Activation | one boot-record write in the store, then a commanded reset (reason line, then the word) | before the record is complete the old image starts; after it the new one starts as a trial |
| First start (trial) | the boot stage records the attempt before the jump; the application confirms itself after its trial time (`update::trial`) | an unconfirmed trial (hang, crash, power cut) is rolled back at the next start |
| Rollback (`ROLLBACK`, or after a failed trial) | `update::boot::rollback`, the boot stage's choice | the rollback target starts, itself as a trial |

`crates/update/src/tests.rs` cuts the power at every flash word and erase of each step, with a
full store (so that a record write compacts) and with torn words. After every cut the radio
starts a valid image, neither image is damaged, and the calibration set and the secret in the
store read back whole. The kept counters over these starts are tested in `safety::kept`.

## 6. Safety core

Everything that can key, unkey or refuse is in `crates/safety`, with the board as its
actuator:

- **Safe state** (`safe_state`, `board/common/src/safe.rs`): the RF control pins of [HIS] HIS 85
  as one table, applied at reset, at every unkey and on the stop path (A3.6).
- **Transmit gate** (`tx`): the arm handshake and token (B10.2), the drop events of Table A3-1
  (A3.2), the arm and edge conditions of the key rule (A3.1a), the calibration gate.
- **Key path** (`keypath`, `cw`, `hp_order`): TX request edges from the owner's High Priority
  packets, CWX through the keyer, break-in and hang delay, keyed timeout, maximum TX time,
  underrun, PA enable, mode class, retunes while keyed (B10.1, B10.5-B10.6, B10.10, A3.9, A3.9c),
  and the order filter for stale packets (B11.6a). A key needs both the board's PA-enable word
  and the path's own (`TX_STATE` bit 4).
- **Drive** (`drive`, `keypath::drive_in_force`): the drive capped from P-PWR-1 at every key,
  before RF (0085), and one drive path for every TX source, REDUCE lowering the drive in force
  (0086). The bands at 0 W are outside the transmit ranges (0084); every band is closed and every
  band limit 0 until the board sets them.
- **Limits** (`limits`): the rows of Table A3-2 as a pure evaluator: caps, reduce, unkey,
  inhibit, fault (A3.4, A3.4a, A3.4c), with 0107 (the WARN hysteresis, inhibits judged again
  after a start, what counts as a trip), 0091 (the under-voltage inhibit while unkeyed) and 0090
  (sensors judged only once record `tx` bit 4 is 1). Their thresholds are pending (Annex P), so no
  row acts in this build.
- **Faults and counters** (`fault`, `counters`, `kept`, `board/common/src/persist.rs`): the
  fault latch, classes and clearing (A3.5), the counters kept over resets without power loss,
  the escalation of the third entry. Kept RAM is read only at start (FAULTMASK reads; T-A3-62).
- **Unexpected stop** (`board/common/src/stop.rs`): every fault vector and the panic path: a
  known stack, the safe pins, the commanded word cleared, one log line (its kind from
  `kept::fault_kind`), a software reset; a second entry resets at once (`kept::StopGuard`).
  `board/check-fault-vectors.py` checks each vector in each ELF.
- **TX path check** (`txpath`): A3.6b, on its own interrupt executor; paused only while keyed and
  while a key or unkey sequence has a pin out (0088 (a)).

## 7. Build checks

`build.sh` runs the host tests, builds both images (and the emulator-only test builds), and
checks each ELF:

| Check | What it guards |
|---|---|
| `board/check-ramfunc.sh` | code that runs during flash work is in RAM |
| `board/check-faultmask.py` | where FAULTMASK may be set |
| `board/check-kept-ram.py` | the kept RAM regions at the same address in all three images |
| `board/check-stack.py` | the deepest call path plus 8 KiB fits the stack |
| `board/check-dtcm.py` | the DDC0 ring in DTCM, out of the stack's RAM |
| `board/check-fault-vectors.py` | every fault vector: stack, pins, then the stop path |
| `board/check-safe-margin.py` | the safe state within 20 µs at reset and on the fault path |
| `board/check-no-test-text.py` | no test-build text in a product image |
| `board/check-size.py` | flash and RAM per image against the budget (`out/size.txt`) |
| `g7250-imgtool seal`, `check` | every loadable byte inside its own region, never in sector 0 |

The size budget: flash, the image's own region (boot stage 128 KiB, a slot 256 KiB); RAM, each
linker region, with the AXI statics held below what leaves the stack 16 KiB (boot stage) or
40 KiB (application). A line above 90 % warns; a line over its budget fails the build. The log
ring and the persist block fill their regions by design.
