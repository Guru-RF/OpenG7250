# DDC0 on the radio: bring-up checklist for the first install (firmware side)

What to measure on the radio when the receive stream (DDC0, port 1035) first runs there. For each
item: how to measure it, the value expected, and what the result decides in the firmware.
Bench-interface terms: management requests (`GET_STATS`, `SET_CALIBRATION`, `IDENTIFY`), the
console, P2 packets. Pins are named only as HIS 80 names them.

TX stays off throughout sections 0 to 7 and 9: none of them keys the radio. Section 8 is the one
keyed check and has its own preconditions; skip it unless every one of them holds.

The emulator results these are compared with are fw/v2-m4 4ad95e47. On the emulator, DDC0 at 48 and
192 kS/s is clean within a handful of packets in 15 s; see section 6 for the one residual.

## 0. Preconditions (nothing streams without them)

DDC0 is offered only with both of these (`P2::ddc0_offered`; `STREAM_STATUS` reason 2 otherwise):

1. **A bus permit build.** `fpga_gate::CLEARED` holds the bus parameters, which today are `None`.
   They come from the radio's measured bus timing (HIS 80 F4-Q1: STB and CMD polarity, set-up,
   strobe width, turnaround, the DRDY edge) through the HIS and gate review, then a firmware commit.
   This checklist starts from that build.
2. **P-RX-2 in the unit's calibration set.** It is written with `SET_CALIBRATION` (Annex P, "P-RX-2
   route"; factory capture and T-B6-28). Without it, `rx_cal` is `None` and DDC0 is not offered.

Check: `GET_STATS` and `STREAM_STATUS` before any session read 9 in every byte (Table B8-3) at
100 Mbit/s. After a host's DDC0 set-up with the run bit, DDC0's byte reads 0.

## 1. The DRDY rate (T-B6-28)

- **Measure:** the DRDY (PE10) period with a scope or counter while a stream runs. Do it at 48, 96
  and 192 kS/s: the period is the same at every rate (HIS 80).
- **Expected:** about 20.83 µs (48 kHz). The firmware assumes 48 kHz ± 10 % (`ddc::DRDY_HZ`,
  `DRDY_TOLERANCE_PCT`), and the DRDY watch also measures the period itself over every 1024
  services, within that tolerance.
- **Decides:** `DRDY_HZ` (and the tolerance) in a commit. Outside ±10 %, the ring size and the
  handler budget must be checked again before streaming (`timing_ring_bridges_the_tick_gaps`,
  `timing_drdy_handler_budget`).

## 2. The DRDY handler's time and entry path

- **Measure:** with a scope on DRDY (PE10), STB (PE9) and CMD (PE8), at 192 kS/s (four samples per
  DRDY, the longest service offered):
  - from the DRDY edge to the CMD strobe of the 0x04 command: the entry path plus the time read and
    the grid step;
  - from the DRDY edge to the last STB of the read: the service up to its last bus cycle.
  Take the worst over a few seconds of streaming.
- **Expected:** the emulator's count is 921 instructions per service at 192 kS/s, the time read 56
  instructions after entry. On the M7 at 64 MHz that is about 15 µs or less, depending on dual
  issue and flash wait states.
- **Decides:**
  - `ddc::DRDY_HANDLER_MEASURED_NS`: the test checks it against the budget, three quarters of the
    shortest period, 14.2 µs.
  - `DRDY_ENTRY_PATH_NS`, assumed 2 000 ns. It is the blind zone of the DRDY watch.
  - Over budget, the handler's cost comes down before 192 kS/s is offered (the read loop's bus waits
    are the largest part), or the rate's offer waits.
  - The remaining EXTI mask window (`fpga_gate::drdy_first`, fw-m2's T1) needs one service plus
    embassy's EXTI handler under the shortest period, 18.9 µs.

## 3. The DRDY service's latency spread

- **Measure:** `GET_STATS` `drdy_gap_max_us` (the longest time between two services of one run)
  after a minute of streaming at each rate, with management requests and a P2 session running as a
  host would use them.
- **Expected:** at most the period plus the spread. emu's trials gave 25 to 42 µs, a spread of
  about 4 to 21 µs. The 21 µs came from a masked sensor step, which 4c3d31ea removed.
- **Decides:** `ddc::DRDY_LATENCY_SPREAD_MEASURED_NS` = `drdy_gap_max_us` less the measured period.
  Its test checks it against `drdy_latency_spread_max_ns()` (15.9 µs). Above that, the late services
  are real: the service came after the next edge. The holder must then be found and moved out of
  the masked or P0 path, as the sensor step was in 4c3d31ea.

## 4. The stream at 48, 96 and 192 kS/s

For each rate, a host stream of at least 60 s, with `GET_STATS` before and after and the console
open:

| Read | Expected (emulator, 4ad95e47) | If not |
|---|---|---|
| `rx_late` | 0 to a handful | late services: section 3's spread, or section 6 |
| `rx_lost` | equal to `rx_late` (each late costs its packet) | more lost than late: a ring overflow (the net task falls behind: section 5) or a refused send |
| `net_send_dropped` | 0 | the CH394's previous SEND not done within about 1 ms: the board link or the wire (section 5) |
| sequence numbers of port 1035 at the host | contiguous, gaps equal to `rx_lost` | a gap not in `rx_lost` is a fault (the host test `rx_lost_is_never_more_than_the_numbers_missing_from_the_stream_t_b11_18` says it cannot be) |
| High Priority status byte 30 bit [0] | set only after a loss, then clear | set without a loss, or a loss without it: a fault (B11.7) |
| console load line (`net: load ...`, every 10 s while streaming) | `busy_net_us_ps` well under 1 000 000 | near 1 000 000: the net task is saturated, losses follow |

At a retune or a rate change the numbers skip at least one without bit [0], and `rx_lost` and
`rx_late` do not move. That is the planned pause (spec 499cbf99).

## 5. The SPI6 board link to the CH394

- **Measure:** SCK on the CH394's SPI with a scope while 192 kS/s streams: its frequency and edges.
  Then the stream of section 4 at 192 kS/s with `SPI_HZ` at 16 MHz (as built). Only then, if the
  edges are clean, a measurement build at up to HIS 40's board-link bound (about 17 MHz, MEDIUM).
  Never above it: HIS 40 gives 62 MHz for the chip and about 17 MHz for the board link.
- **Expected:** a 1444-byte packet's data takes 722 µs at 16 MHz by BDMA. It runs beside the next
  packet's packing (7055069e), so the SPI clock is not the 192 kS/s limit on the emulator.
- **Decides:** `net.rs` `SPI_HZ`, in a commit and only up to the board-link bound. With sections 2
  and 4 clean at 16 MHz, nothing to change; the gain from 17 MHz is about 6 %.

## 6. The wfe residual

- **On the emulator:** about 0.2 a second at 192 kS/s, rarer at 48. A DRDY edge with the core asleep
  in the executor's `wfe` (0x0804085C in 4ad95e47) is taken one period late: one late service and
  one packet lost each. It is not the EXTI mask window (never masked since 4ad95e47). emu suspects
  its own wake from WFE (Renode's time quanta).
- **Measure on the radio:** `rx_late` over 5 minutes of 192 kS/s with an idle host apart from the
  stream. With a scope on DRDY and STB, look for a DRDY edge with no STB burst after it within
  one period.
- **Decides:**
  - 0 on the radio: an emulator artefact, recorded so; no firmware change.
  - About 0.2 a second on the radio too: a firmware fault to find. Next steps: a capture of EXTI
    line 10's pending and mask bits at the missed edge (a debug build), and the executor's sleep
    with SEVONPEND.

## 7. The CH394's command times (Sn_CR clear)

The net task gives up on a command after `ddc::CHIP_POLL_LIMIT` reads of Sn_CR (200, about 2 ms at
`ddc::CHIP_ACCESS_US`). How long the chip holds Sn_CR is not in the HIS (HIS 40 F2-Q6: Sn_CTRL
reading 0 after SEND is open). A SEND not cleared in that bound is taken as under way, not lost
(fw-m2's H1 on b8425c86): its end is SEND_OK, TIMEOUT or the soft reset.

- **Measure on the radio:** with a debug build or a scope on SPI6, the reads until Sn_CR is 0 after
  OPEN, CLOSE, RECV and SEND, the SEND both to a host answering ARP and to one that is gone. Also
  one register access's time (`ddc::CHIP_ACCESS_US`, assumed 10 µs).
- **Expected:** OPEN, CLOSE, RECV and a SEND with a known destination well under 200 reads; a
  SEND that ARPs may hold Sn_CR as long as the ARP: about 1.8 to 2.0 s for a host that is gone
  (HIS 40 F2-Q6: RTIME's default 200 ms and RCN's default repeats, RCN as the ARP repeat count
  HIGH, whether 8 or 9 open; `dhcp_client::SEND_END_MS` = 2.5 s is set over it).
- **Decides:**
  - All under 200 reads, the ARP case aside: the bound stays.
  - Any command but an ARPing SEND near or over it: raise `CHIP_POLL_LIMIT`, within one tick gap
    and the ring (`ddc.rs` test), or poll that command across passes.
  - A different access time: `CHIP_ACCESS_US`.

**A flood to every port at once** (fw-m2's R1 on 8fb3ed7e; the T-A3-13 case). The compile check in
net.rs covers one stuck read a pass: 200 reads (about 2 ms) and the 1 ms pause after it, inside
the ring's two tick gaps (4 ms at 384 kS/s). A flood of short frames to 1027, 1024 and the
management port together can keep each socket's Sn_RX_RSR moving, and the pass then stacks a
stuck stable read on each (read_hp, the 1024 read, the management read), up to about 2 ms each:
past the ring at 192 kS/s and above.

- **Measure on the radio:** DDC0 at 192 kS/s with short UDP frames at line rate to 1027, 1024 and
  7251 at once; `rx_lost`, `rx_late`, `drdy_gap_max_us` and the console's load line, and the
  reads a stable read of Sn_RX_RSR takes under that flood (a debug build).
- **Expected:** `rx_lost` rises during the flood only (the ring overruns, counted, byte 30 bit 0);
  the stream recovers after it.
- **Decides:**
  - A stable read that rarely needs more than a few reads under the flood: bound Sn_RX_RSR's stable
    read tighter than `CHIP_POLL_LIMIT` (its own limit in `ch394`), so the stack fits the ring.
  - Losses only during a flood the spec allows to cost the stream: recorded, no change.

## 8. The overlapped DUC I&Q read (item 3; gate review 172)

**This section keys the radio.** Run it only when all of these hold, and stop at once (release
PTT, end the session) if any stops holding:

1. **ON8ST's go for keying on the radio**, for this session, given before the first key.
2. **The RF output into a dummy load** rated for the radio's full power, or into the HackRF only
   behind the rated 60 dB attenuator. Never an antenna, never the HackRF without the attenuator.
3. **Low drive:** the lowest drive the host can set, and the host's DUC I&Q at a low level, so that
   the output stays well under the dummy load's (or the attenuator's) rating.
4. **The limits in force:** a calibration set with the TX limits of Table A3-2 (`tx` bit 4), the
   keyed timeout at its default or shorter; the SWR and forward power limits not disabled.
5. **The keyed image only:** a build that keys on the radio (a release, or the measurement build of
   `docs/radio-day-build.md`), with or without the `duc-read-blocking` feature; never an
   emulator image (`emu-keys`, `emu-ddc0`, `emu-keys-ddc0`) on the radio.

Keyed beside a DUC stream, `net.rs` reads each 1029 datagram's data by BDMA while the CPU handles
the datagram before (`DUC_READ_OVERLAP`; `ch394` `udp_recv_start` and `RecvPending::finish`). The
bus transcript is a plain read's, but RX_RD and RECV come later after the data: up to the
handling's time, about 0.2 ms more. HIS 40 and the CH394 datasheet give no bound on that time and
do not say it matters (the receive flow is host-paced): MEDIUM, an absent bound.

- **Measure on the radio** (the preconditions above holding): keyed with the owner's DUC I&Q at
  192 kS/s (SSB, a known test signal from the host at low level, for example a two-tone with a
  counter in its samples), for at least a minute:
  `gap_1029`, DUC0 underflow in the status packet, `duc_iq_ignored`, and the RF output (or the DUC
  loopback, if one exists then) against the samples sent. The same with the switch-back image,
  `out/test/g7250-duc-blocking.elf` (build feature `duc-read-blocking`, from `build.sh`).
- **Expected:** every datagram's samples arrive intact (no counter jump in the output not
  matched by a `gap_1029` step), and the underflow is no higher with the overlap than without.
- **Decides:**
  - Intact and no worse: the overlap stays.
  - Data corrupted, or the chip misbehaving with the later RECV: release images take the
    switch-back feature until the cause is found, and this goes to the HIS as a question on the
    CH394's receive timing.

## 9. What goes back into the firmware, in one place

| Measured | Constant or file | Check that guards it |
|---|---|---|
| DRDY rate | `ddc::DRDY_HZ`, `DRDY_TOLERANCE_PCT` | ring and budget tests in `ddc.rs` |
| handler time at 192 kS/s | `ddc::DRDY_HANDLER_MEASURED_NS` | `timing_drdy_handler_budget` |
| edge to time read | `ddc::DRDY_ENTRY_PATH_NS` | `timing_drdy_latency_spread_the_watch_takes` |
| `drdy_gap_max_us` less the period | `ddc::DRDY_LATENCY_SPREAD_MEASURED_NS` | same test |
| SPI6 clock | `net.rs` `SPI_HZ` (≤ HIS 40's board-link bound) | none in code: the bound is the HIS's |
| bus timing | `fpga_gate::CLEARED` | gate review; `fpga_gate` tests |
| Sn_RX_RSR stable reads under a flood to every port | a stable-read bound in `ch394` (none yet) | net.rs ring compile check (one read a pass) |
| DUC I&Q intact with the overlapped read (section 8) | `net.rs` `DUC_READ_OVERLAP`, or the `duc-read-blocking` feature | layout guards on the window; `ch394` transcript test |
| Sn_CR clear times, one access's time | `ddc::CHIP_POLL_LIMIT`, `ddc::CHIP_ACCESS_US` | `the_net_task_s_chip_poll_bound_is_one_tick_gap_and_no_shorter_than_the_send_wait`; net.rs watchdog assert |
