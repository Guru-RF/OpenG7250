# Product runner (step 3)

`harness/g7250emu/product_run.py`, step 3 of `docs/PRODUCT-TESTBENCH-PLAN.md`
and decision 0007. It runs a product firmware image (ELF) against a test list
of the test bench and writes the result file. Format: `testbench/docs/testlist-format.md`
(g7250-testlist / g7250-endpoint / g7250-testresult, v1.3 at fork tb/v1.1
6db1746), product-side material that the emulator side may read.

```
python3 harness/g7250emu/product_run.py <image.elf> <tests.json> [-o result.json] [--run-id ID] [--scope v1.0] [--boot standin|none]
```

The test bench directory comes from `testbench_dir = <dir>` in `local.config`
(git-ignored) or the env `G7250_TESTBENCH`: the directory where
`python3 -m testbench run ...` works. The runner starts it as a subprocess and
never imports it. The result's `testbench.commit` is the bench's own commit: a
`.tb-commit` file in that directory (for a tree unpacked without git, e.g. by
`git archive`), else the commit of the git work tree it belongs to; "unknown"
if neither applies.

## Emulator identity (the image's side, decision 0129)

A 32-bit read of 0x58024BFC (PWR block, offset 0x3FC) returns 0x4737454D ("G7EM") on the emulator in every run,
from power-on, and 0 on the radio: the offset is undefined in the PWR block, and undefined space in a peripheral
reads zeros on the chip (RM0468 Rev 3, Table 7 note 1, p139; HIS 10). The read has no side effect on either. Writes
there are ignored. The value never changes and is not a fixture; tests/baseline/emulator_id_check.py holds it.

The CW element word (fw-m3's emu-keys build from fw/v2-m3 685de7c1, 2026-12-15; spec c8e72a5e Annex P): an aligned
32-bit store to 0x58024BF4 (PWR offset 0x3F4, undefined space below the RF off and identity words, reads 0 on the chip
and here) at each CW element's start and end, behind the image's identity check: bit 31 1 start, 0 end; bits 30..24
the element number mod 128; bits 23..0 the firmware's us uptime mod 2^24. The emulator logs each store with its radio
time in cw.log (FIXTURES); it reads nothing the firmware reads back. tests/baseline/cw_log_check.py.

The RF off word (fw-m3's 0129 build, 2026-12-10): a 32-bit read of 0x58024BF8 (PWR offset 0x3F8, also undefined
space, so 0 on the radio; HIS 10) returns 0 on the emulator, and 1 while the fixture rf_off.fail has fired (see
docs/FIXTURES.md). The emu-keys build reads it after each FPGA RF off: 0 means the RF off took.

## Boot (reset path)

On the radio, 0x08000000–0x0801FFFF holds the vendor bootloader (never written,
his/15) and the product image starts with its own boot stage at 0x08020000
(product decision 0028). Whether the vendor bootloader starts an image it did
not write is HIS-19, open until the F1 drill on the radio. The emulator has no
vendor bootloader, so a product run states its reset path:

| `--boot` | At power-on and after every reset (watchdog, software) | `environment.boot` in the result |
| --- | --- | --- |
| `standin` (default) | **stand-in for the vendor bootloader:** the core takes VTOR, SP and PC from the vector table at 0x08020000, nothing else (no checks, no delays, no vendor behaviour). Assumption: **F1 passes** (HIS-19 open) | `standin-0x08020000` |
| `none` | F1 fails: BOOT_ADD0 = 0x08000000 and an empty first sector; the core finds no vector table and stays halted. Every test reports `error` "no image started" | `none-empty-0x08000000` |

The stand-in and the halt live in the watchdog model's boot path
(`docs/IWDG-model.md`), so power-on, `reset.wdt`, a real watchdog timeout and
a software reset all take the same path. The own self-test programs
(`--selftest`) boot from their own vector table at 0x08000000. The runner
self-check program `net_test` is linked at 0x08020000.

## What one run does

Per test (or once per list with `"boot": "per-list"`):

1. Skip without booting: `target` `host` or `needs-radio` (unless the row's
   `also` names the emulator: since 2026-12-08 such a row runs here when the
   runner offers all its needs; lane/mklist.py copies `also` from the bench's
   catalogue), a `scope` other than the one selected, or a `needs` fixture the
   runner does not offer (`fixture:<name>`).
   The row load gate (since 2027-01-02): with `G7250_ROW_LOAD_GATE=<n>` a
   row that is not skipped first waits, sampling every 60 s, while the 1- or
   5-min host load is at or above n. Its wall time starts after the wait, and
   a line at the wait's start and end goes to the descriptor in
   `G7250_ROW_LOAD_GATE_FD` (else stderr). A wait is capped at
   `G7250_ROW_LOAD_GATE_CAP_S` (default 43200 s host). At the cap the row and
   every later row are `error` "runner: row load gate cap: ...", with the
   value, the time waited and the load named. A shared boot keeps running
   while a row waits. The gate only delays a row: its verdict is unchanged.
   m1_smoke's runner self-check sets it to its step gate value.
2. Boot the image on the Main platform with the generic models only (DMA,
   DMAMUX, USART2, ADC, MDMA, PA plant, GPIOE + FPGA at the his/80 rate, SPI6 +
   BDMA + DMAMUX2, CH394, IWDG + reset flags, PWR, DBGMCU, EEPROM and I2C
   devices), plus the network bridge and the bench agent. No
   stock image map, no stock-only shim.
3. Wait until the image has programmed an address into the Ethernet
   controller; else `error` "the image configured no IP address ...". The wait
   counts in radio time where the emulator's clock answers: it gives up only
   after 180 s of emulated time and 180 s of host time. At the wall cap
   (`G7250_BOOT_WALL_CAP_S`, default 1800 s host) it is a runner fault
   ("runner: the address wait's wall cap ...", naming the radio time reached and
   the host load), not an image result.
4. Write `endpoint.json` (radio address as the image set it, three hosts: two
   in its subnet and one outside, `radio.connect`, `broadcast.send_to`, the
   control socket, the offered fixtures) and run the test bench for that test.
5. Stop at `timeout_s` of emulated time (`error` "timeout: ... emulated"), or at
   a wall-clock cap.
6. Take the bench's JSON line, add `duration_s` (emulated), `wall_s` and
   `artifacts` (console, console_timed, network.pcapng, trace files). The
   console is exactly what the image wrote; `console-timed.txt` has the same
   lines, each prefixed with its emulated time in seconds (start of the line). If the test failed or
   broke and the emulator logged accesses to parts it does not model, the
   status becomes `error` with reason "not modelled: <peripheral>/<register>"
   (named by ST RM0468 peripheral and offset only).

Run directory: `.private/product-runs/<run-id>/` (git-ignored), with
`result.json` and one directory per test (or `list/`): `console.txt`,
`network.pcapng`, `trace-<n>.jsonl`, `endpoint.json`, plus the emulator's own
`renode.log` and generated platform files, which stay on the RE side. Only
pass/fail and the image's own output are relayed to the product side.

Exit code: 0 no fail and no error, 1 a fail, 2 an error.

## Network (address mapping, format section 3)

The CH394 model (`docs/CH394-model.md`) exchanges UDP datagrams with the
runner over a local TCP link (`harness/g7250emu/benchnet.py`, `Bridge`):

- Port plan per boot: a base B chosen from 10000, 17500, 25000, 32500 (four since
  2026-11-29, for up to 4 lanes per host; before, 20000, 30000, 10000), the first whose
  whole span (B + 1024 … B + 8299) can be bound. The four spans are 11024–18299,
  18524–25799, 26024–33299 and 33524–40799: disjoint, above 11000, clear of the ports the
  format doc uses as examples (41024–47451, 52000–52299) and below macOS's ephemeral
  ports (49152–65535). Since 2026-11-30 (up to 8 lanes per host) four more bases follow:
  12500, 15000, 20250, 28250. A base binds only its used ports (three blocks of about 300
  in its span: B + 1024 … B + 1335, B + 7250 … B + 7551, B + 8000 … B + 8299), so the four
  added bases sit between the first four's blocks; every base's used ports are disjoint from
  every other's and clear of the reference model's default ports
  (`tests/baseline/port_base_check.py`). The bridge binds its UDP sockets without SO_REUSEADDR, so a port
  another process holds fails the check. If no base is free, the test is `error`
  "runner: no free local port base ...", before anything boots. B is recorded in
  `endpoint.json` as `runner.port_base`.
- A lane pins its base with `G7250_LANE_PORT_BASE` (lane/lib.sh exports it from the
  local.config key `lane_port_base`): only the eight values above, anything else is
  `error` "runner: G7250_LANE_PORT_BASE=...: not one of the lane port bases ...". A pinned
  base that another process holds is `error` "runner: the lane's port base B is in use
  ...", never a move to another lane's base. Each test's Boot is closed before the next
  is made, and a power cycle keeps the Boot's bridge, so one lane needs one base.
  Checked without an emulator by `tests/baseline/port_base_check.py` (m1_smoke [2o]).
- `radio.connect[P]` = 127.0.0.1:(B + P) for the spec ports 1024–1035,
  7250, 7251. A datagram the bench sends there from local port p reaches the
  image from `hosts[i].ip`:p (host i owns p by its `ports` range).
- A datagram from the image to `hosts[i].ip`:p is sent to `hosts[i].bind`:p
  from `radio.connect[<radio source port>]`.
- `broadcast.send_to.limited[P]` = 127.0.0.1:(B + 100 + P),
  `directed[P]` = 127.0.0.1:(B + 200 + P) for 1024 and 7251: the image receives
  the datagram as a broadcast on port P. A datagram from the image to the
  limited or directed broadcast address goes to the bench port it names.
- `radio.former` (format v1.10, 2026-11-26): after the radio moves address (the
  image writes a SIPR other than the published one), `{"ip": <the address before
  the last move>, "connect": {P: 127.0.0.1:(B + 300 + P)}}` for every spec port,
  in the endpoint file and in every `net.endpoint` answer; absent before any move;
  after a second move it names the address just before that move. A SUBR change
  with the same SIPR is no move. A datagram the bench sends to `former.connect[P]`
  reaches the chip with destination former.ip on port P, so the chip drops it
  (`not our address` in net.log) unless SIPR holds that address again. A datagram
  from former.ip would come from `former.connect[P]`; the chip always sends from
  its current SIPR, so after the move none does. The ports B + 300 + P (B + 1324 …
  B + 1335, B + 7550, B + 7551) lie inside the claimed span and clear of every other
  runner port (connect B + P, send_to B + 100 + P and B + 200 + P, hosts B + 8000 …
  B + 8299).
- `radio.formers` (2026-12-14, the coordinator's go after ek27: T-A1-35 could not
  probe an address two moves back): every address the radio has held in the run,
  oldest first, `[{"ip", "current", "connect": {"1024": 127.0.0.1:(B + 1340 + k),
  "7251": 127.0.0.1:(B + 1370 + k)}}]`, slot k in the order first held (0 to 7; a
  ninth address takes the oldest one's slot, which then leaves the list); the
  address the radio holds now is in it with `current` true. 0.0.0.0 is no address
  held. In the endpoint file and every `net.endpoint` answer once the radio has an
  address; kept over power cycles, as radio.former. A datagram to an entry's
  `connect[P]` reaches the chip with destination that entry's ip on port P: the
  chip drops it (`not our address`) unless SIPR holds that address. radio.former
  stays as it was. The ports lie in the former block's free part and clear of
  every other base's (port_base_check). bridge_frames_check, T-EMU-36.
- The radio gives its address up (2026-12-14, the coordinator's go after ek29:
  T-A1-35's DHCPNAK case found no old-address entry): when the image writes SIPR
  0.0.0.0 (after a DHCPNAK, at a lease's end, and at every start) the chip reports
  it: the address the radio held becomes `radio.former` and its `radio.formers`
  entry has `current` false until the image writes an address again; `radio.ip`
  keeps that address (from 2026-12-14 evening: 99c7e81c gave radio.ip 0.0.0.0, and
  the bench lost its discovery after every RESTART, power cycle and FACTORY_RESET
  in the 5a33f2a7 count, which is void); the hosts stay as they are, and
  0.0.0.0 is never held nor made radio.former. Back to that same address later is
  no move (radio.former as before the 0.0.0.0); another address is a move from the
  one given up. Before the radio's first address a 0.0.0.0 is not published (the
  runner waits for a real one). bridge_frames_check (a reply after the return reaches
  the bench from connect[1024]), T-EMU-36 (a restart after a give-up: answered from
  the connect map within 30 s, radio.ip never 0.0.0.0).
- Every host-to-chip frame carries the destination IP (type 8: capture time,
  source IP, destination IP, ports, flags, data); the capture records it as given.
  Checked by bridge_frames_check (m1_smoke step [2k], no emulator) and T-EMU-36
  (runner-selfcheck.json, step [7]: net_test FI moves the address; delivery on the
  current map, the drop for the old one in net.log, a second move).
- `hosts`: two in-subnet addresses (the 20th and 21st host of the image's
  subnet) and 10.99.0.20 outside it, on 127.0.0.1. They are fixed for the boot: worked out
  again only when the radio moves to another subnet or onto a host's own address, not when its
  address moves within the subnet and not while SUBR reads 0.0.0.0 (until 2026-11-25 a lease from
  .50 to .10 moved hosts[0] from .20 to .21, and a DHCP borrow gave sources in a /24 around the
  radio; tests/baseline/bridge_hosts_check.py, m1_smoke step [2j]). hosts[0] owns 1024 … 7250,
  so the fixed source ports 1024 and 7250 some spec tests need are bound at the
  same numbers (both checked free before booting); hosts[1] and hosts[2] have
  B + 8100 … B + 8199 and B + 8200 … B + 8299. Format v1.12: where hosts[0] lists both, the
  endpoint's fixtures name the flag `fixed_ports` (the need of T-B3-33 and T-B8-19), so lane 1
  of a split run offers it and the others (`G7250_NO_FIXED_PORTS=1`) do not; `lane/mklist.py`
  puts the tests with that need on the fixed-port lane and stops when the need, its own list and
  its code scan disagree (tests/baseline/fixed_ports_flag_check.py, m1_smoke [2x]).
- Every datagram in both directions is written to `network.pcapng`
  (Ethernet/IPv4/UDP, wall-clock time stamps).
- The bridge's reader thread (every frame from the chip) never asks the agent. dhcp.log: a message
  from the radio carries the CH394's exact SEND time (`t_us`); a reply of the server carries the
  SEND time of the message it answers, marked `"t_us_approx": true` (net.log has its arrival).
  Until 2026-11-27 the server read the emulated time from the agent for every message in that
  thread, so during a long agent request (`time.wait`, `time.advance`) every radio datagram behind
  a DHCP message was held until the request ended, then passed on in a burst (T-A1-100 on
  fw-4e567d2: 8.4 s). Checked by tests/baseline/dhcp_reader_check.py (m1_smoke step [2m], no
  emulator). Before that date a host-time gap in what the bench received from the radio, around a
  DHCP message during such a request, is the bridge's, not the image's.

## Boot event and exact pin changes (spec 0045)

- `{"kind": "boot", "at": "0x08020000", "pc": "<reset handler>", "t_us": T}`:
  the core executes its first instruction after a reset (power-on, power cycle,
  power cut, watchdog or software reset). `at` is the vector table the core boots
  from (0x08020000 under the stand-in), `pc` the reset handler from it. The runner
  arms it after the image is loaded (`sysbus.spi1.agent ArmBootHook`); later resets
  re-arm it.
- Watched pins: the 11 HIS 85 safe pins, PH9 and the latch/strobe pins PA11,
  PH12, PD13, PG2, PG5. A trace start emits the state of each of them (and of
  the requested pins); hw.observe `pins` lists them.
- In the boot phase (10 ms of emulated time after a boot event) pin changes of the
  watched pins come from write hooks on the GPIO ports (MODER, OTYPER, PUPDR, ODR,
  BSRR) at the instant of the write. Afterwards the 50 us sampler reports changes,
  as before: the handler at every GPIO write slows emulation about tenfold.
  Exceptions after the boot phase, at the store (t_us and seq the store's, in the MCU's order): port A while key.log,
  the pa_dac.fail key mode or the DUC key mode runs; ports A, C, F and H while rf.log runs, and for the whole run with
  `G7250_STORE_HOOKS=1` (2026-12-27, diagnostics, never in a counted run: the T/R and SEND lines against PA10 in a row
  that never starts rf.log, such as T-A3-81). Every other watched pin (PB14 among them) comes from the sampler: its
  t_us and seq are the sample's, up to 50 us after the store, in the sampler's list order (PF4, PF6, PC7, PH11, PA10,
  PH10, PB14, PB10, PD12, PB5, PD5, PH9, PA11, PH12, PD13, PG2, PG5). The PA DAC words and resets and chain A's bytes
  and latch edges are always at the write (their models).
- `hw.trace start` returns `{"file", "t_us"}`: `t_us` is the emulated time of the
  start; replayed boot events lie before it.
- (2026-12-01, tb's 0088) every latched PA DAC word is a trace event `{"kind": "pa_dac", "channel", "value",
  "t_us"}` at the exact emulated time of its LD edge (the bias channels are 2, 7 and 8), and the DAC's reset line
  going low is `{"kind": "pa_dac_reset", "t_us"}`; with chain A's frames and latches and the T/R and enable pins in
  the same trace, the bias leaving its safe level can be placed against the key frame and the T/R moves. Since
  2026-12-08 (tb, T-A1-104, T-A1-106) the event also has `raw`, the two bytes as shifted in (hex, 4 digits), before
  the decode of the cleared HIS 85 word; PB14's edges are gpio events of the same trace (a watched pin).
- `reset.wdt` returns once the reset has happened.
- Within 10 ms (emulated) of a boot event a gpio event also carries
  `since_boot_us`: executed instructions since the boot event / core MHz. In that
  phase each instruction is its own translation block, so the count is exact; it
  assumes one instruction per core cycle (flash wait states, bus latencies and
  dual issue are not modelled) and excludes time in WFI/WFE. It is a lower bound
  for the hardware, not a worst case.
- A trace started after a boot begins with the last boot event and the boot-phase
  gpio events, with their original `t_us` (before the start time).
- Self-test: `tests/fakebench/boot.json` (T-EMU-16, trace starts with the boot event).

## Format v1.6: net.log, key.log, link events

Which logs survive a power cycle (2026-11-27), within one test's emulator series (a `power.cycle`
or `power.cut` starts a new emulator):
- kept across it, entries with `boot`: console.log, flash.log, sock.log, eth.log (since
  2026-11-27), dhcp.log (the bridge's server), hw.trace (restarted in the new emulator, the same
  file), and the fixture log;
- ended by it: net.log and key.log. They live in the emulator's CH394; a read after the power
  cycle sees the new emulator's log, which is off until started again. The runner's own net-log.jsonl
  and eth-log.jsonl per test hold every boot.
- net-log.jsonl and eth-log.jsonl per emulator (since 2026-12-09): the first 100000 entries and the last 100000; between them,
  when more came, one entry `{"dir": "gap", "dropped": N, ...}` (t_us that of the last dropped entry). Before, a
  flat cap of 200000 dropped every entry after it (a flood test lost the rest of its log).

- `ip.conflict` raises in the fixture log (2026-11-27): every `ip.conflict` call is recorded; a raise
  answers `{"t_us", "already_set"}`, `already_set` true when IR bit 7 was still set from an earlier
  conflict the image had not cleared, so that raise added nothing. A frame that sets the bit by
  `auto` carries `"conflict": "set"` (or `"already set"`) in eth.log. Checked by T-EMU-38 and
  tests/baseline/conflict_record_check.py (m1_smoke step [7]).

- `eth.log {action: start|read|stop, from?}` (offered since 2026-11-26): the MACRAW
  frames of socket 0 in emulated time, kept by the CH394 model: `from_radio` when the
  image's SEND executes, `to_radio` when a frame is placed in the RX buffer, `dropped`
  (with `reason`) for one the chip did not take. Entry: `t_us`, `dir`, `len`, `dst`,
  `src`, `ethertype` (a number), `arp` {`op`, `sha`, `spa`, `tha`, `tpa`} for ARP, else
  `hex` (at most 256 bytes). Pages and caps as net.log. Since 2026-11-27 the server keeps it
  across power cycles, as sock.log: it records from the chip's always-on frame log from the
  start on, pulls it at reads and before a power cycle, and every entry carries `boot`; the cap
  (100000 entries) counts over all boots. Before that date the log lived in each emulator, so one
  started before a power cycle read nothing after it (T-A1-70 and T-A1-71 on fw-4e567d2: "not
  judged: eth.log holds no ARP frame"). Checked by T-EMU-37's last check. Always on for the runner too:
  each test keeps `eth-log.jsonl` (artifact `eth_log`, with `boot`). Before 2026-11-26
  socket 0 stayed closed in MACRAW, and the runner marked T-A1-69 to T-A1-73 and
  T-A3-06 "not modelled: MACRAW"; that marking is gone. Checked by T-EMU-37
  (runner-selfcheck.json, step [7]) and bridge_frames_check (step [2k]).

- `arp.peer` (offered since 2026-11-27): simulated hosts on the radio's link, kept by the
  bridge across power cycles. They see the ARP frames the image sends on MACRAW socket 0
  and answer through the chip (frame type 11), placed like datagrams.
  - `{action: "set", ip, mac?, answer_probe?: false, defend?: false}` adds or replaces
    the peer at `ip`. The default MAC is 02:00:00:00:99:<last byte of ip>. A peer answers
    an ordinary ARP request for its address with a reply to the sender. With
    `answer_probe`, it answers a probe of its address (sender IP 0.0.0.0) with a reply
    to the prober's MAC, target 0.0.0.0. With `defend`, it announces its address
    (broadcast, sender and target the address) when the radio announces or uses it.
  - `{action: "announce", ip, count?: 1, mac?}`: `count` gratuitous ARP announcements
    of `ip`, the first at once, then 2 s of radio time apart (the RFC 3927
    ANNOUNCE_INTERVAL; an emulator choice, the format leaves the gap open). Answer
    `{t_us, count}`.
  - `{action: "clear", ip?}` drops that peer, or all. Answer `{peers}`.
- `ip.conflict` (offered since 2026-11-27): the CH394's IR bit 7 (CONFLICT).
  - `{action: "raise"}` sets it now (answer `{t_us}`).
  - `{action: "auto", on}`: while on, the peers' frames go as type 12, and the chip sets
    CONFLICT when such an ARP frame arrives with its sender IP the chip's own non-zero
    SIPR, with the link up (an emulator assumption of format v1.6).
  - The image clears the bit by writing 1 to it, as for the other IR bits.
- Checked by T-EMU-38 (runner-selfcheck.json, step [7]): MACRAW with MFEN, a probe
  unanswered and then answered, announce with count 2 at 2 s of radio time, defend with
  auto (CONFLICT on arrival), raise, BCASTB dropping a peer's broadcast, clear, the
  refusals, and FJ at the end. Also by arp_peer_check (step [2l], no emulator), which
  covers the peers' answers in the bridge and type 12.
- `macraw.fail {on: true|false}` (format v1.6 item 4, offered since 2026-11-28, for T-A1-76): while
  on, every OPEN of socket 0 in MACRAW fails, on every try: Sn_SR stays SOCK_CLOSED (0x00), an
  emulator choice (the format says only "fails to open"). Held until `{on: false}`, kept across
  power cycles (in the new emulator's start-up script, as `ch394.silent`) and across the image's
  own resets; gone with the test's emulator, so the next test starts without it. Answer
  `{on, was}`; `on` must be a boolean and alone. Each call is in fixture-log.jsonl. Checked by
  T-EMU-41 (runner-selfcheck.json, step [7]): three failing OPENs in a row, UDP on socket 1 beside
  them, two more after a power cycle, the OPEN succeeding after off, the refusals, FJ at the end.

- `net.log {action: start|read|stop, from?}`: every UDP datagram at the radio in
  emulated time, kept by the CH394 model: `to_radio` when the datagram is placed
  in the socket's receive buffer (the image can first see it), `from_radio` when
  the image's SEND executes; `dropped` when the chip did not take it, with
  `reason` (`link down`, `no socket`, `no buffer`, `buffer full`, and since
  2026-11-26 `not our address`). Entry: `t_us`, `dir`, `socket`, `radio_port`,
  `peer` (ip:port as the radio sees it, the endpoint's host addresses), `len`,
  `head` (first 16 payload bytes, hex). Pages of at most 5000 entries
  (`from`, `next`, `count`); a cap of 100000 entries, beyond it `dropped`.
- `key.log {action: start|read|stop, from_key?, from_hp?, from_rf?}`: `key` = chain A's
  latched frame has bit 7 set and its output enable PA10 is low (the bench's
  choice from HIS 85); every change with `tr` (the four T/R levels) and
  `bias_nonzero` (PA DAC channel 2, 7 or 8 written non-zero). While the log runs
  the port A write hook stays active, so PA10 changes are exact. `hp`: every
  datagram received on radio port 1027 with `seq` (payload bytes 0-3, big
  endian), `b4`, `b5`. `rf` (2026-12-20, tb's T-A3-81, spec f4b990b6): every
  change of RF on as rf.log's `rf` (key 1 AND PA DAC channel 1, the drive, above
  0), `{t_us, on}`, so `on` 0 at the drive's latch to 0 (the image's RF off,
  30 to 32 ms before the key bit clears in the 3683aa56 runs), at the key off or
  at the DAC reset; checked at every chain A latch edge, port A write and PA DAC
  latch or reset (the plant reports these whether or not a trace runs). Pages and
  caps as net.log (`count_key`, `count_hp`, `count_rf`, `next_key`, `next_hp`,
  `next_rf`, `dropped`; `rf` shares key's cap). tests/baseline/key_rf_check.py
  (m1_smoke [2zze]); runner self-check T-EMU-17 (empty on net_test).
- Trace event `{"kind": "link", "up", "speed", "t_us"}`: the CH394's link at
  power-on (at the boot event) and every change (link.set, a reset of the chip by
  RST#). A trace start replays the last one after the boot phase. The model does
  not model PHY renegotiation time: after a chip reset the link is up at once.
- Self-test T-EMU-17 (runner-selfcheck.json).

## Format v1.7: net.inject, time.wait

- `net.inject {host, from_port, to_port, at_us: [...], payloads: [hex]}` ->
  `{"t_us": [...]}`: each datagram is placed in the CH394 at emulated now +
  its offset, exactly, at any emulation speed. "now" is taken on the emulation
  thread; the answer gives every placing time. The datagram comes from
  `hosts[host].ip:from_port` (a port the bench has bound, so the radio's answers
  reach it as usual) and goes through the same receive path as a bridged one
  (socket by port, buffer size, the "buffer full" drop rule, the 8-byte header,
  RECV); in net.log it is a `to_radio` (or `dropped`) entry with
  `"injected": true`.
- `time.wait {us}` -> `{"t_us": now}`: returns when emulated time has advanced
  by `us` (the bench's waits in radio time).
- Self-test T-EMU-18 (runner-selfcheck.json).

## Format v1.8 (part 1): gpio.force, dac.force, time.advance

- `gpio.force {pin, target: idr|odr|moder, level|mode, from_us?, duration_us?}`
  -> `{pin, target, level|mode, t_us}`: `idr` holds the pin's input-register
  bit at `level` (a board fault; persists across reset.wdt, released with
  `level: null` or by power.cycle); `odr` writes the pin's output bit once and
  `moder` its 2-bit mode once (`mode`: input, output, af, analog), as a
  corrupted register the image may re-apply. `from_us` and `duration_us` are
  exact in emulated time: the start is scheduled in the emulator, the release
  (or, for odr/moder, the write-back of the previous value) exactly
  `duration_us` after the start. Trace events `force` and `release`.
- `dac.force {channel: 2|7|8, value, from_us?}`: the PA DAC channel's output word
  is written as a simulated firmware fault; `value: null` restores the word
  the image last wrote. Trace event `dac_force`. Since 2026-12-06: `value` 0..1023 (10-bit DAC; outside refused),
  and `hold: true` keeps the word against the image's later latches until `value: null` (T-EMU-72).
- `rf.log {action: start|read|stop, from?}` (2026-12-06, tb's first tier): the keying events `{t_us, kind, value}` of
  kinds `key`, `tr_lines`, `tr` and `rf` at the moment the image commands each change; no `send` (the HIS does not name
  the SEND line). docs/FIXTURES.md, T-EMU-73.
- `sensor.raw {signal, value}` -> `{}` (2026-11-30, tb's ADC1 fixture, format version to come): the ADC1
  conversion result of `signal` from the next conversion on, as given (no scaling to the resolution the image
  set, no clamp: a value above 4095 reaches the image). `signal`: supply (INP1, PA1_C), forward (INP2, PF11),
  reverse (INP3, PA6), pa_current (INP4, PC4), pa_temp (INP5, PB1). It takes precedence over the harness's own
  input voltages and the bias-trim plant until set again, `{clear: true}` (every signal back to its voltage), or
  a power cycle. An unknown signal, a value that is not an integer >= 0, or another argument: ok false. Trace
  event `adc_raw`. Offered with the clear option in `fixture_options`.
- The endpoint's `emulator.proposed` (2026-12-01; first `model.proposed`): `G7250_MODEL_PROPOSED="0084,0085,..."` names
  the proposed decisions the image follows, as the reference model's `--proposed` does, so the bench's proposed rows
  (branch tb/proposed) run; the bench reads the list from `emulator.proposed` or `model.proposed`, whichever the target
  gives. Never under a `model` key: the bench takes an endpoint with one for a reference model and counts its
  radio-time waits in host time (the trial of 2026-12-01 lost 21 tests to it); tests/baseline/model_proposed_check.py
  holds that a proposed run's endpoint still reads as an emulator. For an uncounted trial only: run-info.json records it
  as `model_proposed`, and its line says "an uncounted trial".
- The endpoint's `emulator.build_pwr2` (2026-12-01, tb ae2f360 for 0094): whether the build holds S2 and T3
  (P-PWR-2), a fact of the build the emulator cannot see, so stated only as the run is told: `G7250_BUILD_PWR2=1`
  or `0`; unset, not stated, and the bench skips 0094's parts by name. Another value refuses the endpoint.
  run-info.json records it as `build_pwr2`.
- The endpoint's `emulator.image` (2026-12-22, tb's notes for the eec20e76 count, the coordinator's go): the fw image
  as text. `G7250_EMULATOR_IMAGE` as the run gives it (a count sets "fw/v2-m1 <8-char id>", e.g. "fw/v2-m1 eec20e76");
  unset, BUILD.txt's revision (8 characters) and its build lines, e.g. "eec20e76 emu_keys_build+emu_ddc0_build", or
  "eec20e76 repro" with none; no BUILD.txt with a revision: not stated. Printable ASCII of 1 to 80 characters, else the
  run stops. tb notes it beside T-B6-09's and T-B10-55 to -57's loss share.
- The endpoint's `emulator.build_prf3` (2026-12-13, tb d18fde5b for T-A1-36, -41, -49 and -51): the build's P-RF-3
  mode, e.g. "mode1". Read from the image folder's BUILD.txt line `build_prf3: <mode>` when it has one, else as the
  run is told: `G7250_BUILD_PRF3=mode<n>` (the emu-keys and count runs set mode1: fw-m3 says every current build is
  mode 1); neither: not stated. `none` (2026-12-14, the coordinator: fw's plain count folder 5a33f2a7 says
  `build_prf3: none`) is a build with no P-RF-3 mode, given as `emulator.build_prf3: "none"` (explicit, unlike a
  folder without the line). Any other value, or a run value against the image's line, refuses the endpoint.
  run-info.json records the run's value as `build_prf3`.
- `G7250_CH394_SOCK_DIAG=<file>,<socket>,<from_us>,<to_us>[,<pc_us>[,<hex addr>:<bytes>]]` (2026-12-15, the
  coordinator for fw-m4's DDC0 stall; diagnostics only, off by default, never in a counted run): one JSON line per
  event inside the window of emulated time, to the file: the image's writes to that socket's Sn_CR (`cmd`), Sn_IR
  (`ir_clear`) and TX_WR (`tx_wr`, at its low byte), runs of Sn_CR reads (`cr_reads`: count, last value), Sn_IR reads
  that change (`ir_read`), each SEND the chip takes (`send`: TX_RD, TX_WR, length); from the bench agent, every image
  write to the EXTI CPU mask register 1 (`exti10_mask`: bit 10 as `v`, `changed` for bit 10, and since 2026-12-20
  the whole word as `imr` and the bits the write changed against the word written before as `chg`, both hex, all
  bits at the first write; for fw-m4, bit 13 beside bit 10), a PC sample every `pc_us` (`pc`; since 2026-12-21
  also `lr`, hex, and `ipsr`, the running exception number, 0 in thread mode), and every
  image write into the watched range (`watch_write`: address, width, value, PC); since 2026-12-27 (fw-m4, T-B11-18's
  swallowed DRDY edges) up to 8 ranges joined by `+`, e.g. `58000080:12+E000E104:4+E000E184:4+E000E284:4` for the
  EXTI CPU mask, event and pending registers 1 and the NVIC set-enable, clear-enable and clear-pending words of IRQs
  32 to 63 (a malformed range is left out with a warning, the others kept); since 2026-12-27 (fw-m4's rx WATCH log)
  each `watch_write` also has `lr` (hex) and the FPGA model's last DRDY service, `svc_us` (the image's last 0x04
  command that served an edge) and `svc_edge_us` (that edge), null before the first; a range written with a leading
  `r` (e.g. `r58021010:4`) watches the image's reads instead, logged as `watch_read` with the value read and the same
  fields. Since 2026-12-28 (fw-m4 through the coordinator, T-B11-17's one-number skip) also the image's TX_FSR reads of
  that socket (`fsr_read`: the value at the low byte's read, logged when it changes, `reads` since the last such line)
  and its TX buffer data writes (`tx_data`: `bytes` written and the `first` 16-bit address, closed by the socket's
  next logged event, so the bytes before a `tx_wr` are that datagram's). tests/baseline/sock_diag_check.py
  (m1_smoke [2zy]; fsr_read not covered there: net_test never reads TX_FSR). A PC sample is a synchronisation point of the emulation: a dense one (every 5 us) changes the
  image's timing enough to keep a timing-dependent fault away (T-B6-09's hang, 2026-12-21).
- `G7250_WDT_SNAPSHOT=1` (2026-12-21, the coordinator for fw-m4's DDC0 hang; diagnostics only, off by default, never
  in a counted run): at a watchdog expiry (the IWDG counter at 0, or the fixture `reset.wdt`), before the reset, the
  hardware trace gets `{kind: "wdt_snapshot", pc, lr, sp, xpsr, ipsr, stack: the 64 words above SP, stack_code: the
  code-like words among them (Thumb addresses in the main flash, bit 0 cleared, at most 16)}`. It adds nothing to the
  run before the expiry, so it does not change the image's timing. The bench agent installs it through the watchdog
  model's `BeforeWatchdogReset` hook at every boot. tests/baseline/sock_diag_check.py case (5) (m1_smoke [2zy]).
  Since 2026-12-22 (the extra expiry state): with the variable, the watchdog's own counter runs each period in two
  phases, to 2 ms of LSI ticks before the expiry and then the rest (`PreWatchdogExpiry` between them; no extra timer,
  no extra event while the image refreshes: a first version with a second timer re-armed at every reload changed the
  emulated timing); the hook fires only when the image has stopped refreshing, and from then the agent samples PC, LR and IPSR every 100 us into a short ring and notes the FPGA
  model's DRDY count. The snapshot then also has `exti_cpupr1` (EXTI CPU pending register 1), `nvic_active` (IABR0..7),
  `drdy_count`, `drdy_window_us`, `drdy_in_window`, `drdy_per_s` and `ring` (each `{t_us, pc, lr, ipsr}`); after the
  fixture `reset.wdt` (no late refresh window) the ring is empty and the DRDY window fields null. The sampling runs only
  in those last 2 ms, when the image is already stuck. Runner self-check T-EMU-89 (a real expiry under hw.trace);
  sock_diag_check.py case (6).
- `emulator.hp_last_taken` (2026-12-27, the coordinator for T-A3-81 (a)): for T-A3-81 (testlist_run.py HP_LAST_TAKEN,
  port 1027) the result names, per trial end in net-log.jsonl (a datagram taken on 1027, then 90 ms or more without
  one, in the same boot), `{boot, last_taken_us, read_us, first_us, lag_ms, refused, host_delay_max_ms}`: the last
  datagram taken into the socket (the radio's arrival), the image's next read on 1027, the first datagram taken in the
  40 ms before it and the lag between them, the refusals ("buffer full") and the largest host delay in that stretch.
  The bench's final keepalives reach the image in bursts (host delays of 27 to 120 ms in the 27 Dec runs), up to 40 ms
  after the bench's last packet; the image's keyed timeout runs from the last one it took. `gaps` lists the net log's
  gap entries, since a gap hides the trial ends inside it (key.log's hp list, kept with G7250_KEEP_ANSWERS=key.log,
  covers every trial). A note, never a status.
- `G7250_AGENT_ASK_S=<s>` (2026-12-27, tb's T-A3-13 on cd323efe through the coordinator): how long the runner waits
  for the emulator's answer to each agent request a bench call sends (sensor.set's adcraw, hw.observe, hw.trace and
  the others); default 10 s, from 1 to 25 (below the bench's 30 s socket timeout); not a number or outside the range
  stops the run before the first boot. A call can set its own with the argument `agent_timeout_s` (docs/FIXTURES.md),
  which wins over the env for that call. No answer within it: the call's error answer, carried_out "unknown". The
  result's `emulator.agent_timeout` names `{job_s (the env's value or null), default_s, calls: [{op, s}]}` when the
  env or a call set one. The runner's own steps keep their own timeouts (30 s for the log reads). The slow-call note
  ("fixture call over its limit", SLOW_CALL_S 10 s) is separate: only a note, never a status.
- `G7250_DRDY_LATCH_CHECK=1` (2026-12-27, fw-m4 through the coordinator: T-B11-18's single misses with the core in WFE
  and nothing logged clearing line 10; diagnostics only, off by default, never in a counted run): right after each DRDY
  pulse, with EXTI CPU IMR1 bit 10 set, the FPGA model reads EXTI CPU PR1. A pulse that left bit 10 clear gives a
  hardware-trace event `{kind: "drdy_unlatched", edge_t_us, pc, halted, pr_before, pr_after, imr}`; a pulse that found
  bit 10 already set (an edge merging with one not yet served) gives `{kind: "drdy_merged", edge_t_us, pc, halted}`.
  The emulator log gets "FPGA: drdy latch check: N edges checked, U unlatched, M merged" once a second of emulated
  time. Two bus reads per edge, no write. tests/baseline/drdy_latch_check.py (m1_smoke [2zz5]).
- `G7250_PC_HOOKS=<file>,<from_us>,<to_us>,<hex addr>[:<label>][,...]` (2026-12-27, fw-m4 through the coordinator: the
  time driver's handler and its critical section around T-B11-18's single misses; diagnostics only, off by default,
  never in a counted run): a code hook at each listed address (up to 32, Thumb bit cleared; a malformed one left out
  with a warning); every execution inside the window appends `{t_us, ev: "pc", pc, label, lr, primask, ipsr,
  exti10_pending, irq40_pending, svc_us, svc_edge_us}` to the file (the EXTI CPU pending bit 10 and NVIC ISPR1 bit 8
  at the hit; the FPGA model's last DRDY service and its edge). Each hit costs host time: list addresses that run
  rarely (a timer handler's entry, its CPSID and PRIMASK restore, its return), never a hot loop. Re-installed at
  every boot. tests/baseline/pc_hooks_check.py (m1_smoke [2zz4]).
- `G7250_IRQ_PROBE=<file>[,<from_us>,<to_us>]` (2026-12-22, the coordinator for fw-m4's T-B6-09 hang question;
  diagnostics only, off by default, never in a counted run; unset, nothing is installed: no hook, no timer). The
  window is in emulated us since the time base, as the agent's other times (e.g. `...jsonl,17000000,40000000`);
  without the two numbers the whole run. A malformed value (not one or three comma-separated parts, a bound that is
  not a plain integer, from_us not below to_us, no file name) turns the probe off with a warning in the emulator log
  (`agent: irq probe OFF: ...`), so a typo never gives a heavy run. Before the window there is one timer event (at
  from_us) and nothing else; inside it the bench agent samples every 1.37 ms of emulated time (since 2026-12-24; 1 ms
  before, which on a 1 ms timer period read TIM6 CNT at the same phase every time) and, at the first sample
  where VTOR is not 0 and the vector entries of exception 56 (EXTI15_10) and 70 (TIM6) are in the main flash, hooks
  those two handler entries (Thumb bit cleared; re-read at every sample and moved if VTOR or an entry changes); at
  to_us the hooks are removed and the timer stops. A hook counts each entry, a tail-chained one too (the PC goes
  there either way). JSON lines appended to the file, written per bucket, window edge or dump, never per entry (the
  rings keep raw values, formatted only at a dump):
  - `{kind: "boot", t_us, instructions_counter, from_us, to_us, sample_us, words, return_hook, light, bucket_us,
    edge_count}` (edge_count: the GPIOE model's counters were found); `{kind: "window", edge: "begin" | "end" |
    "over" (a boot after the window), t_us}`; `{kind: "hooks", t_us, vtor, h56, h70}` at each (re)install;
  - per 100 ms of emulated time inside the window (about 100 samples) `{kind: "bucket", t0_us, t1_us, samples,
    entries56, entries70, entries70_inside56 (exception 56 active in the NVIC when 70 entered), samples_ipsr56,
    samples_ipsr70, samples_ipsr0, samples_other, instr_delta (executed instructions), cyccnt_delta (DWT CYCCNT, 32-bit
    wrap), tim6_cnt_first, tim6_cnt_last, tim6_cnt_changes (samples whose TIM6 CNT differs from the previous),
    samples_b10, samples_b13 (EXTI CPU pending register 1 lines 10 and 13 set), entries56_b10, entries56_b13 (set at
    the entry), returns, returns56, returns56_b10, returns56_b13 (exception returns in the bucket, those of exception
    56, and of those the ones with line 10 or 13 pending as the handler left; null without the core's interrupt-end
    hook), return_args (the hook's arguments seen in the bucket, up to 8; this Renode passes none, 18446744073709551615),
    return_ipsr (the IPSR read at the hook, up to 8: the returning handler's exception number; it decides "exception
    56" whenever the argument is not an exception number), core_mips (the core's
    instruction rate as the clock model set it, PerformanceInMips: instructions per emulated us at most), pe10_edges
    (DRDY edges that reached PE10 in the bucket, the GPIOE model's EdgeCount), drdy_blocks (its DrdyCount: the FPGA's
    blocks), samples_ipsr71, samples_act71 (IRQ 55 = exception 71 active in NVIC IABR1), exti_imr1, exti_rtsr1,
    nvic_iser1 (each `[first, last, samples where it changed]`: EXTI CPUIMR1, RTSR1, NVIC ISER1), words}`;
  - at a watchdog expiry (chained before the snapshot's `BeforeWatchdogReset` hook, which still runs; also before or
    after the window: what the rings hold) or on the agent command `irqprobe dump`: `{kind: "dump", why, t_us, window:
    before | inside | after, entries, samples}` then the last 2 s as `{kind: "ring_entry", t_us, exc, instr, b10, b13,
    act56}` and `{kind: "ring_sample", t_us, ipsr, pc, tim6_cnt, cyccnt, instr, b10, b13, act56, act70, w, act71,
    pe10_edges, drdy_blocks, exti_imr1, exti_rtsr1, nvic_iser1}` (the
    samples; at most 200000 entries kept). `irqprobe` alone answers `{on, window, hooks, buckets, ring_entries,
    ring_samples, light}`.
  `G7250_IRQ_PROBE_LIGHT=1` (2026-12-25, fw-m4's (b) through the coordinator: in e9z the entry and return hooks slowed
  the emulator 330 to 1700 wall s per emulated s inside the window, at about 48 k entries a second): no handler-entry
  hooks and no interrupt-end hook (entries*, returns* null, no ring entries), a bucket per 10 ms of emulated time
  (about 7 samples); the DRDY edges per bucket stand in for the entry count. Everything else as above.
  Since 2026-12-28 (fw-m4 through the coordinator, T-B11-18's long no-service gap: IPSR 0 with PRIMASK set is a masked
  section, another IPSR a vector that does not return, no instructions a sleeping core): every sample also reads
  PRIMASK and BASEPRI and the NVIC's set-pending word ISPR1. Each bucket gives `samples_primask` (samples with PRIMASK
  1), `samples_ipsr0_primask` (those in thread mode), `samples_basepri` (BASEPRI not 0; these three null if the core
  names no such register) and `samples_ispr40` (IRQ 40, EXTI15_10, pending: ISPR1 bit 8); each `ring_sample` carries
  `primask`, `basepri` and `nvic_ispr1`. The samples already gave EXTI PR1 lines 10 and 13, CPUIMR1, NVIC ISER1 and
  IABR (act56, act70: TIM6 active) and TIM6 CNT. Not in the light mode: the entries (which exception was taken first
  after a gap, or a SEV); only the full probe's entry hooks see those. In light mode the rings
  are now also dumped once when the window ends (`why: "window end"`), so the last 2 s of samples (PC, IPSR,
  PRIMASK, instructions) before to_us are kept without a watchdog or an agent command: choose to_us just after the
  stretch to see. Emulated time moves only while the core runs or sleeps, so a host stall makes a run slower in
  wall time and never shows as a bucket without instructions.
  `G7250_IRQ_PROBE_FRAME=1` (2026-12-27, fw-m4 through the coordinator, T-B11-18's late DRDY services: a masked
  late entry against a slow bus read; full probe only, ignored with `G7250_IRQ_PROBE_LIGHT=1`): each exception 56
  entry also keeps LR (EXC_RETURN), the stack pointer its frame went to (MSP, or PSP when EXC_RETURN bit 2 is set),
  the stacked return address and xPSR (frame +24 and +28) and BASEPRI and PRIMASK as the handler's first instruction
  sees them; a `ring_entry` line then carries `lr, sp, stacked_pc, stacked_xpsr, basepri, primask`. The rings are
  dumped once when the window ends (`{kind: "dump", why: "window end", ...}`), so a short window needs no watchdog
  or agent command. Keep the window short (tens of ms): the entry hooks slow the emulator as above.
  `G7250_IRQ_PROBE_WORDS=<addr>[,<addr>...]` (2026-12-24, fw-m4's request through the coordinator; gate 281 N3: the
  image's own words): up to 12 aligned RAM words (8 before 2026-12-25) (hex, 0x20000000 to 0x3FFFFFFF; others left out with a warning), read
  at each sample; the bucket's `words` gives per word `{addr, first, last, min, max}`, a ring sample's `w` the values.
  The addresses come with the run (from the image's symbols), never from the emulator's code.
  The exception-return counts come from the core's interrupt-end hook (`AddHookAtInterruptEnd`, taken by reflection;
  its argument is the exception number); the boot line's `return_hook` says whether it was installed.
  Reads only (EXTI CPU pending register 1, CPUIMR1 and RTSR1, NVIC IABR1 and ISER1, TIM6 CNT, DWT CYCCNT, VTOR, the
  vector table, the GPIOE model's two counters and the listed words). The
  sample and the hooks are extra emulation work inside the window (a sample is a synchronisation point, 200 times
  sparser than the 5 us that kept T-B6-09's hang away), so a hang that needs exact timing may still shift. The first
  version (0eb6e41a: the whole run, 100 us samples, a text line built per entry) took about 13 min host for 16 s
  emulated.
- A row whose setup fails (2026-12-14, after the 5a33f2a7 count: a refused BUILD.txt line) frees what the setup
  opened at once (the bridge's ports, the fixture server, the agent, an emulator if one started) and is an error
  naming the cause (`runner: ...`); before, the row's bridge stayed bound and every later row of the lane waited
  G7250_SPAN_WAIT_TEST_S (900 s) for its own base and failed. tests/baseline/setup_fail_check.py (m1_smoke [2zx]).
- The endpoint's `emulator.measurement_build` (2026-12-08, tb and fw, T-A1-104, T-A1-106): true when the image
  folder's BUILD.txt has the exact line `measurement_build: true` (fw's measurement folder, a copy of build.sh's
  out-measurement; a release folder never carries it); absent otherwise. The runner reads only that line.
- `store.map {}` -> `{file, sha256, text}` (2026-12-01, agreed with tb for 0104): the store map of the build, as fw
  wrote it, from the image folder: the file named `*store-map*.txt` that the folder's SHA256SUMS lists, checked
  against its sum. The emulator does not interpret it; the bench parses fw's text. No such file: ok false "no store
  map in the image folder"; a file that does not match its sum, or listed but missing: ok false naming it.
- `sensor.set {name, raw, while_keyed?, follow_drive?}` -> `{}` (format v1.11, in raw form as agreed with tb on 2026-12-01): `name`
  supply_mv, fwd_power_mw, rev_power_mw, current_ma or pa_temp_mc, the ADC1 inputs of sensor.raw (INP1, 2, 3, 4,
  5). The HIS gives no conversion constants for them (calibration on the radio), so a value in engineering units
  answers ok false "not in HIS: <name>"; the bench converts with the simulated calibration set it writes and gives
  `raw`. `while_keyed: true`: the raw value reads only while RF is on, the TX levels off their safe levels (the moment
  key.log reports as key 1 with the bias on: chain A's key output active with its enable, a bias output above 0),
  judged at every conversion, and 0 otherwise (CW gaps, the hang delay). `{name, clear: true}` clears it; it lasts
  like sensor.raw (until set again, cleared, or a power cycle). Setting one form clears the other. RF on since
  2026-12-15 also needs the drive above 0 and no RF-off word read since the key latch. `follow_drive: false` (with
  while_keyed only; 2026-12-15, the coordinator for T-A3-73): the value reads while RF is held, key 1 with the bias on
  and no RF-off word read since the latch, whatever the drive (power that does not follow the drive, a fault case);
  0 while not keyed. The agent's `RfState` gives `rf_held` beside `rf_on`. `fixture_options` lists `follow_drive`.
  `fixture_options` lists `raw` for sensor.set (tb ee60839: the bench then sends raw, converting with the endpoint's
  `sensor_conv {name: [scale, offset]}`). The endpoint gives no `sensor_conv` yet: no run's calibration set has one
  (P-SEN-1 has no encoding until 0095), so the bench skips those tests.
- `fpga.frame {}` -> `{frame, writes}` (2026-11-30, name and shape proposed to tb): the last configuration frame
  the image wrote with command 0x01, as lower-case hex (`null` before any), and how many 0x01 commands it sent
  since the boot. A power cycle clears both.
- `fpga.rx {tone_hz, level}` -> `{}`: the RX tone that command 0x04 reads, a complex tone of `tone_hz` at `level`
  (0 to 1 of full scale), from the next sample on; `{clear: true}` brings back the platform's tone (1000 Hz, 0.01).
  It outlives a power cycle (the signal at the antenna is outside the radio). Offered with the clear option.
- `supply.sim {result: "mismatch"|"timeout"|null}` -> `{}` (format v1.12, agreed with tb): from the next power-on
  (a power.cycle, or the start after a power.cut) and every one after it until `null`, the PWR model starts in that
  state: "mismatch" locks another valid supply configuration than the one the image writes first (CR3 reads back
  other supply bits, ACTVOSRDY set); "timeout" lets the write take but never sets ACTVOSRDY, VOSRDY or SMPSEXTRDY.
  Each test's result carries `emulator.supply_at_power_on` (the boot and the state of each such power-on). Another
  result, no result, or another argument: ok false.
- `time.advance {us}` -> `{t_us}`: Renode's advance-immediately mode (idle time
  skipped to the next timer event) until emulated now + us. The gain depends on
  how much the image idles: fw-d01f507 with no traffic, 2.7 times real time.
  The bench sends nothing during it but net.inject. The trace pin sampler pauses
  during an advance (one sample at its end), and at its end the time source's
  host stopwatches move forward by the time gained, so the emulation goes on at
  real time instead of stalling until host time catches up. The fixture server
  polls the emulated time to the target, so other calls are answered meanwhile.
- Self-test T-EMU-20.

## Fixture calls over 10 s
The test bench waits 30 s for the answer of a fixture call (tb 5fcdcf5); the stand-in bench does the
same (it waited 10 s before). A `power.cycle` answers when the new emulator has started and its
machine runs (emulated time above 0; since 2026-11-27: before, it answered when the agent connected,
before the flash was loaded, and a power cycle or cut right after it dumped an empty flash, T-EMU-40),
which took 4 to 10 s on a loaded host and can take longer. So that such a wait does not become a silent pass,
every call over 10 s is in the result: `emulator.slow_fixture_calls` of its test (wait, the parts of a
power cycle, agent requests over 1 s inside the call, the 1-minute load), a line in its `reason` also
when it passes, and a count `slow_fixture_calls` for the run. A call not answered at the end of the
test is listed as such. A `time.advance` has its own limit (the advance plus 60 s, at least 120 s), and a
`time.wait` 10 s plus 1.5 times its wait divided by r, the row's own radio-to-wall ratio. A `time.wait` waits in
emulated time, which runs below real time: about 0.79 unkeyed (a 10 s wait took 12.7 s in every count's T-A1-100),
about 0.22 with the image keyed at 192 kS/s (T-A3-81 (b)'s paced 5.2 s waits took 22.8 to 33.5 s). r is the median
of the row's last 20 answered `time.wait` calls of 100 ms or more (each one's wait over its wall seconds), at least
0.1, and 1.0 before the row has one; ratios of an earlier row do not count. So a wait at the row's own speed is not
noted, and a stalled one still is. A noted `time.wait` carries its limit and r (`limit_s`, `ratio`). (Before
2026-12-20 the limit was 10 s plus twice the wait.) The note never sets a status. Checked without an emulator by
tests/baseline/slow_calls_check.py.

## Shifted bursts: not evidence
Each test's `emulator.bursts` lists the bursts of datagrams the bridge delivered, with the largest delivery shift in
emulated time (the host could not hand them over at their own spacing). Two rules make a pass or fail an error with a
reason starting "not evidence": for T-B5-20, a burst the bench names in its checks shifted by more than 200 us; and
(since 2026-12-10, the coordinator) for T-B3-36, any burst of 3 datagrams or more shifted by more than 1000 us, since
its 1 s burst window and its 60 s store-write gap are judged on radio times (SHIFT_LIMIT_ALL_US in testlist_run.py;
tests/baseline/shift_all_check.py). Since 2026-12-26 (the coordinator) a burst is grouped per boot and radio port
(datagrams to one port, each within 100 ms of the one before; each burst carries its `radio_port`), and T-B3-36's
rule looks only at port 1024, the Set IP burst (SHIFT_LIMIT_ALL_PORTS): tb places that burst with net.inject, and the
management requests it sends through the host bridge (port 7251) are not judged on their timing. In the 660a2a4e
count two such requests, shifted 20 to 23 ms, had joined the Set IP burst 76 ms later and made the bench's pass an
error.

## Format v1.9 fixtures

`flash.dump`, `flash.fill` (docs/FLASH-model.md), and:
- `reset.flags {flags: [...]}`: the next MCU reset (not a power cycle, which starts a new
  emulator with the power-on flags) shows exactly these RCC_RSR flags: software, watchdog, pin,
  power-on, brown-out, window-watchdog, low-power; `[]` for none. RAM is kept as over any reset;
  the trace names the true cause.
- `log.corrupt {seq}`: offered only where the runner was started with `G7250_LOG_RING=<address
  of the kept ring>`; the address is not in the endpoint. Layout as the product's (docs of the
  firmware side): little-endian 64-bit words, 48 bytes of header copies, then 64 entries of 96
  bytes, entry at base + 48 + (seq mod 64) x 96; word 0 is seq (low) and uptime (high). One bit of
  the first text word is flipped at the next MCU reset (after the old run's last write, before the
  new run's first read), once; an entry the image overwrote before it is not changed, and a power
  cycle drops it. An entry whose number is not there at the call is refused. A change of the
  firmware's layout makes the fixture wrong. (8a2a100 changed the RAM at once, while the image
  ran: the log.corrupt checks of T-A1-91 in the runs on that build do not count.)
- Every `flash.ecc`, `flash.fill`, `log.corrupt`, `cpu.fault` and `power.cut` call with its answer
  is in the test folder's fixture-log.jsonl, with `boot`, the boot of the call. Every `flash.dump`
  call is there too, without the data: `args` {address, len} and `answer` {ok, len given} or {ok: false,
  error}. (T-EMU-28 fails a check by name, "dump failed at offset X: error", when a dump is not given in
  full, never reading a short dump as content; its case 6 checks that, dump_log_check.py in m1_smoke [11].)
- Every bench request and its answer is in fixture-log.jsonl as `{"op": "call", "of": <fixture>}` (2026-11-28):
  `t_wall`, `wall_s`, `boot`, `args` (long values shortened), `ok`, and for an error `error` and `carried_out`;
  `cycle_waits` when it waited for a power cycle, `why` when an agent request gave no answer (`cycle`,
  `no_link`, `timeout`). Each wait is also its own `{"op": "cycle_wait"}` entry. result.json gives per test
  `emulator.fixture_requests`: `calls`, `cycle_waits`, `cycle_wait_max_s`, `errors_not_carried_out`,
  `errors_carried_out_unknown`.

## Run-level notes

Every result.json has `notes`, the gaps of the emulator that hold for the whole run: the bus fault of a double ECC
read is not delivered (unless the bench marks the word with `flash.ecc {address, type: double, bus_fault: true}`,
2026-12-01: then every CPU read of it gives CFSR PRECISERR and a BusFault, or a HardFault with BUSFAULTENA clear,
the stacked PC the reading instruction's, no BFAR; listed as `bus_fault` in `fixture_options`; ST RM0468's flash
ECC section, a public reference, not checked on this unit), and (since 2026-11-29, gate review 11 F3) the CH394's own ARP in UDP mode is not modelled:
the model's SEND delivers at once, with no ARP request on the link, Sn_DMAC not filled and no Sn_INT TIMEOUT
(docs/CH394-model.md, "Not modelled").

## Runner self-check fixtures

Offered always and named in the endpoint under `self_check_fixtures`, but not in the format until tb asks for them
(2026-11-29):

- `eth.frame {dst, ethertype, len}`: one Ethernet frame on the link to the chip's MACRAW socket 0, placed as
  arp.peer's frames are and recorded in eth.log. `dst` is `own` (the radio's MAC as the endpoint names it),
  `other` (a unicast MAC that is not the radio's), `broadcast` or `multicast` (01:00:5e:00:00:fb). `ethertype` is
  0x0600..0xFFFF (default 0x88B5), `len` is 60..1514 (default 60). It answers `{dst, ethertype, len}`. T-EMU-43
  uses it for the receive filter (CH394DS1 V1.2 table 7-8, gate review 11 F1 and F2).

## Error answers: carried_out

Every error answer of a fixture (`{"ok": false, "error": ...}`) also has `carried_out` (2026-11-28; the endpoint
names it under `fixture_error_fields`). A bench reads this field, not the text:

- `false`: not carried out, so a retry is safe. The request was refused (bad arguments, not offered, the emulator
  said no), or it came during the runner's power cycle and the cycle did not end within its limit ("emulator not
  ready: the power cycle did not end within 20 s ...: not carried out"), or no emulator was connected ("emulator
  not ready (no link to the emulator): not carried out").
- `"unknown"`: it may have been carried out, fully or partly, so no blind retry. An agent request was sent and not
  answered within its timeout ("no answer from the emulator within <t> s to '<request>': it may have been carried
  out ..."), time.advance ran out after it had started, or the handler failed after its first step.

A bench request that comes while the runner power-cycles the emulator (power.cycle, power.cut, a timed cut) waits
until the cycle has ended, the new emulator connected and its clock running, at most 20 s
(`G7250_CYCLE_WAIT_S`, below the bench's 30 s socket timeout). It then runs on the new emulator. Before
2026-11-28 it got "emulator not ready" at once, with no record (T-EMU-28 in calibration run A; T-EMU-42 and
m1_smoke [16] check it ten times in a row). The agent's line protocol has no request ids: after a request timed
out, the next request lets a late reply come for 0.5 s and drops it before it sends. A `power.cut` entry
  also gets its outcome: `fired` true with `fired_boot` (the boot it fired in) and `fired_entry`
  (the flash.log entry it ended: op, address, t_us, fraction_done or the torn word, and `same_data`, `unidentified` or `overwrite` when
  the entry has them; `at_us` for a time cut), or `fired` false with `outcome` (dropped at the power cycle that ended its boot,
  replaced by a later `power.cut`, not fired by the end of the test, or, for `at_power_on`, not
  armed: no power-on after it). An `at_power_on` entry has `armed_boot`, the boot it was armed
  for. A test's entry gives the `flash.ecc` calls of that test
  (`emulator.flash_ecc`), and its reason names each one that was not in force when answered.
- The runner refuses a run folder that is already used (it would append to the old logs).

## cpu.fault: a processor fault at a chosen emulated time (0075, way (a))

The name and the shape are this emulator's proposal; the bench format lists the fixture as pending
and does not call it yet.
- `cpu.fault {at_us | in_us, mode?: "any"|"thread"|"handler", exception?, within_us?: 1000000, faultmask?: 1}` →
  `{at_us, mode, exception, within_us, stub, faultmask?}`: from `at_us` (emulated us since the boot, as `hw.trace`)
  or `in_us` from now, the core's mode is looked at in a time event, between translated blocks, and
  then every 10 us of emulated time until `at_us + within_us`. When it is the mode asked for (thread:
  IPSR 0, and since 2026-12-01 FAULTMASK 0: a thread-mode moment with FAULTMASK 1 is held back, as the core could
  not take the fault there (a lockup, 0075 point 5's residual), and the record gives `held_by_faultmask_set` and
  `waited_for_faultmask_us`; a window with no such moment ends "missed" and the read answers ok false naming
  FAULTMASK; handler: IPSR not 0, or the one `exception` number given, 2 to 178; any), the PC is set to
  an undefined instruction (UDF) in the emulator's own stub memory at 0x0FFF0000 (a range the chip
  leaves reserved; a fetch there on the chip would itself fault). Since 2026-12-01 the stub memory is mapped only
  in a boot whose test needs `cpu.fault` (the list's `needs`; lane/mklist.py adds it to CPU_FAULT_TESTS, T-A3-62,
  until the bench declares it; a per-list boot maps it when any of its tests needs it). Without the need, cpu.fault
  is not in the endpoint's `fixtures`, a read or a clear answers as before, and an arming call answers ok false
  "cpu.fault not offered in this test", not carried out (tests/baseline/fault_stub_check.py). The whole stub (4 KiB) is UDF, with a
  branch-to-self (B .) right after the first: a UDF that does not trap stays in the stub, it does not run
  off its end (until 2026-11-25 the rest was zero words: T-A3-62 ran on to 0x0FFF1000 and Renode aborted
  the machine). The core takes the fault as for an
  undefined instruction: HardFault with HFSR FORCED and CFSR UNDEFINSTR, or UsageFault when the image
  has set USGFAULTENA. The registers and the stack are the image's; the stacked PC names the stub,
  not the image's code (way (b), a patched instruction, is not built: the stacked PC is not judged).
- The condition `faultmask: 1` (mode handler only; any other value is refused): a sample in the mode
  asked for injects only while FAULTMASK is 1; one with FAULTMASK 0 is held back and counted, and the
  window goes on. A test that checks FAULTMASK at the injection asks for it: without it the first sample
  in a handler can come before the handler's own `cpsid f` (T-EMU-35 on 2026-11-27, 1 of 19 runs).
- `cpu.fault {read: true}` → `{state, mode, exception, at_us, until_us, samples, faultmask?, held_by_faultmask?, injected: {t_us, pc,
  ipsr, stub, faultmask, basepri, primask, priority}, no_entry_pc?, entry: {t_us, exception, handler,
  cfsr, hfsr, stacked_pc, stacked_ipsr}}`; `priority` is the running exception's (NMI -2, HardFault -1,
  else the SHPR or NVIC_IPR byte; null in thread mode). `state` is `armed`, `injected`, `entered` (the
  first entry of the HardFault, MemManage, BusFault or UsageFault vector after it), `lockup` (1 ms of
  emulated time after the injection no entry came and the core is in the stub or at 0xEFFFFFFE, the
  address the architecture gives a locked-up core; `no_entry_pc` is the PC then; the core stays there
  until a reset, e.g. the watchdog's), `missed` (the mode did not come within the window; nothing done)
  or `dropped` (an MCU reset before the injection, or between the injection and the entry; a lockup
  stays `lockup` over the reset). A power cycle starts a
  new emulator, without the fixture. A new call replaces an armed one. In `hw.trace` the events
  `{"kind": "fault", "result": "injected"|"missed"|"lockup", ...}` and `{"kind": "fault_entry", exception}`.
- The sampling step is 10 us: a handler shorter than that can be missed for a long time, and the
  first instruction of a handler is not hit on purpose (a hook at the handler's address would do
  that; not built). The entry latency is not cycle-true. Not modelled: bus faults (also imprecise
  ones), MemManage without a real MPU violation, stacking and unstacking faults, lazy FP stacking,
  LOCKUP as the chip does it (a fault inside HardFault or with FAULTMASK set): Renode 1.17 puts the PC
  at 0xEFFFFFFE with no vector entry (T-EMU-35: a fault in a handler with FAULTMASK 1); the fixture names
  it `lockup`, but what the chip does after it (the debug state, the reset) is not modelled, so no test
  may rest on more than "the image stops until a reset". A fault while the core is stalled by a fetch during a masked erase lands at the
  polling loop's fetch from RAM.
- Checked by T-EMU-29 (tests/fakebench/cpu-fault.json, m1_smoke step [12]) against the bench image
  net_test.c: thread mode, the handler of exception 44, UsageFault, a missed window, a reset before the
  time, and the image's own handler seeing the same frame (IPSR, CFSR, HFSR, stacked PC and IPSR,
  EXC_RETURN). T-EMU-35 (same list): the condition faultmask 1 holds back an injection in the same handler
  without FAULTMASK (net_test FH: missed, samples held back, refusals), then a fault in the handler of
  exception 44 with FAULTMASK set (net_test FN, with the condition): lockup, the masks and the priority recorded, the image back after a watchdog reset. Every call is in fixture-log.jsonl.

## cpu.stall: thread mode (or one handler) held while interrupts run (2026-12-22)

Agreed with tb for spec's T-A3-82 (and fw-m4's KH1 backstop); the full argument list, record and refusals are in
docs/FIXTURES.md `cpu.stall`. It uses cpu.fault's stub memory: the PC is saved and set to a loop at
0x0FFF0800 (since 2026-12-22 two branches jumping to each other, not a branch-to-self; cpu.fault's bytes at the
stub's start unchanged) in the nearest synced state after a 10 us sample (from S) sees the mode asked for, thread or one exception
number, and put back at the release in a synced state when the core is at the loop (the PC is never written from a
timer while the core runs; 2026-12-22, after 03ec8bdf's hook at the loop never ran on m5). The stub is mapped, and cpu.stall offered, only in a boot whose test needs `cpu.stall`
(testlist_run.py: a test's needs cpu.fault and cpu.stall each offer only their own fixture, per test also in a
per-list boot; a per-list boot maps the stub when any test needs either). Without the need an arming call answers ok false "cpu.stall not offered in this
test", carried_out false (T-EMU-91). The trigger on_hp counts the CH394 model's RECV commands on a socket bound to
port 1027 (the image's read of a datagram, as net.log's recv entries); PB14 low is the PA plant's DAC reset edge
(the hw.trace pa_dac_reset event); the FPGA counts are the FPGA model's command counters by code. Limits: an
exception frame stacked while held names the stub as its return address; the other registers keep the image's
values; WFI/WFE in the held code are never reached while stalled. Runner self-check T-EMU-90 and T-EMU-91
(tests/baseline/cpu_stall_check.py, m1_smoke [2zz2]); on_hp and release_on pb14_low are not covered by them.

## The emulator process

The runner records an emulator process that ends unasked (any exit code) and the macOS crash
reports of the emulator written in a test's or the run's time window (names only; result
`emulator_crash_reports`, also in result_report.py, 0 included; `null`: the folder is not
readable). A test with either is an error ("the emulator process died"), never a pass, fail or
hang of the image.

Since 2026-11-29 (before calibration run B, two lanes on one host) a crash report counts only when the crashed
process's pid (the report's `"pid"`) is one of the Renode processes this run started. Its time in the window is
the second filter. A report in the window with another pid is another process's crash, such as the other lane's
Renode. It goes into `other_process_crash_reports` (per test under `emulator`, and per run) with its name and pid,
and never makes a test an error. A report whose pid can't be read counts as ours, named "(pid not readable:
counted as ours)". Checked without an emulator by `tests/baseline/crash_pid_check.py` (m1_smoke [2n]).

`crash_report_folder` in result.json says what the runner could see: `read`; `absent` (the user's
~/Library/Logs/DiagnosticReports does not exist: macOS makes it at that user's first crash report, so none was ever
written; counted as none, `[]`); or `not readable` (`emulator_crash_reports` is then `null`: no claim about
crashes). The lane's stats scripts print "not readable" for `null`, never 0. Before 2026-11-29 an absent folder also
gave `null`, as in the m5cmini runs of calibration run A.

## Format v1.8 (part 3): the flash controller fixtures

`flash.log`, `flash.timing`, `flash.fault` (also `{op: erase, end_after_us}`, decision 0081), `flash.ecc`, `power.cut
{after_flash_words | during_erase | at_address}` (also `{during_erase | after_flash_words,
at_power_on: true}`, for the next power-on), `slot.corrupt`, `ch394.silent`;
the endpoint carries `flash_timing {erase_us, program_us, t_erase_max_us, source}`,
and `net.endpoint` answers the same whole endpoint (with `minor`, `usart1_timed` and
`time_scale`; before, these were lost at the bench's first `net.endpoint`).
What each does in the model: docs/FLASH-model.md "Format v1.8".
- `flash.log` runs from power-on; `start` moves the read origin, entries of every boot
  carry `boot`; the server pulls the layer's log at reads and before a power cycle.
- What a new emulator must keep (power cycle): the flash dump, the ECC words (and the
  torn word of a cut), the `flash.timing` erase duration, the rest of `ch394.silent` and
  `macraw.fail` when on go into its start-up script.
- `ch394.silent {boots}`: for the next `boots` MCU boots (a reset of any kind) the CH394
  gives no answer: MISO reads 0xFF (HYPOTHESIS: the level of an absent chip is not in the
  HIS), writes and arriving datagrams are ignored.
- A new `power.cut` (any form) replaces one still armed.
- `power.cut {clear: true}`, `flash.fault {clear: true}`, `cpu.fault {clear: true}` (2026-11-26): drop
  what is armed and has not fired, with no power cycle. Offered always since 2026-11-28 (tb's
  request; before, only with `G7250_FIXTURE_CLEAR=1` on the stand-in bench), and named in the
  endpoint: `"fixture_options": {"power.cut": ["clear"], "flash.fault": ["clear"], "cpu.fault":
  ["clear"]}` (tb puts it into the format as v1.11). `clear` must be `true` and alone. With nothing
  armed a clear is no error (`{cleared: []}` or `{cleared: false}`); no clear resets the radio or
  moves the emulated clock (it only disarms a timer, a hook or the flash layer's armed fault).
  - `power.cut`: the cut armed in this boot (at_us, after_flash_words, at_address, during_erase, also
    one placed in an erase that runs now) and an `at_power_on` cut for the next power-on; answer
    `{cleared: [the args of each]}`; each such entry in fixture-log.jsonl gets `fired` false and
    `outcome` "cleared by power.cut clear (boot N)".
  - `flash.fault`: answer `{cleared: true|false}` (whether one was armed). **Limit:** an erase that a
    `never_end` fault has already taken is not ended by a clear; a reset ends it, as before.
  - `cpu.fault`: answer `{cleared, state_before}`, `cleared` true when it was armed and had not fired. **Limit:** a clear after the injection does not undo the
    fault (the image is in its handler or locked up); it only stops a later sample. The stub memory
    at 0x0FFF0000 stays mapped for the rest of that test's boots (only a test that needs cpu.fault has it).
  - The clear calls are in fixture-log.jsonl as `{"op": "clear", "of": <fixture>}`, never as a
    `power.cut` entry.
  - The stand-in bench (tests/fakebench) registers the clear as the undo of every arm; the undos of a
    test run only when it raises, so the next test in the list starts with nothing armed.
- Self-tests T-EMU-22, T-EMU-23, T-EMU-39; m1_smoke [15] (a raise in T-EMU-22's silent stretch and
  in T-EMU-23 with an erase fault armed; T-EMU-39 after them finds nothing armed).

## RAM and reset causes

- **AXI SRAM** (320 KiB at 0x24000000) holds a pseudo-random pattern with a fixed seed
  (0x7250) at every power-on (a power cycle starts a new emulator), never zeros and never
  the old content; results carry `environment.axi_sram_at_power_on`. `G7250_RAM_FILL=0`
  switches it off (diagnostics). **DTCM** (128 KiB at 0x20000000) likewise, with its own seed
  (0x7251, since 2026-11-30: fw/v2 zeroes its DDC0 ring there at start); results carry
  `environment.dtcm_at_power_on`. The other RAMs (ITCM, SRAM1/2/4, backup SRAM) are zero at
  power-on. A software or watchdog reset keeps the AXI SRAM (T-EMU-23 checks 0x2401E700
  and 0x2401FFFC). Not modelled: an ECC error on reading RAM not written since power-up.
- **RCC_RSR** (0x580244D0): power-on 0x00E80000; a watchdog reset IWDG1RSTF | PINRSTF, any
  other reset SFT1RSTF | PINRSTF, added to what is set; RMVF clears all (docs/IWDG-model.md).
  The alias at RCC + 0x130 is not served.

## Fixtures (format section 4)

Offered now: `hw.observe`, `hw.trace`, `hw.input`, `power.cycle`, `power.cut`,
`reset.wdt`, `link.set`, `ctrl.set`, `time.scale` (fixed 1.0), `net.broadcast`,
`net.hosts`, `net.outside` (format v1.11, tb 97b288f, since 2026-11-30: the last hosts entry,
10.99.0.20 or 192.0.2.20, has `in_subnet: false` and reaches the radio by connect and both broadcasts). `time.advance`, the `dhcp.*` calls and `sensor.set` (raw form) are offered since; the full list,
with each fixture's arguments, answers, refusals and limits, is docs/FIXTURES.md. A test that needs a fixture the
run does not offer is skipped with `fixture:<name>`.

- `hw.observe`: snapshot with the keys of the format, from the HIS 85
  safe-state items: pin levels, the last frame latched into SPI1 chain A
  (latch PA11) and chain B (latch PH12), ATU latch writes (PD13, PG2, PG5), the
  PA DAC words (`null` if never written) and PB14.
- `hw.trace`: `start {pins}` returns `{"file"}`; `stop` returns
  `{"events", "dropped", "file"}`. One live JSON Lines file per start
  (`trace-<n>.jsonl`, flushed per event). Events: `gpio` (pin, electrical
  level; pins sampled every 50 µs of emulated time, latch edges exact), `spi`
  (SPI1 transfers, `cs` null, data as hex), `reset` (`power` after a
  `power.cycle`).
  One change of a pin's state (level, mode, pull) gives one `gpio` event,
  whichever path sees it first: `hw.input`, the 50 µs sampler, a latch edge or
  the boot-phase port hooks. A `hw.input` that does not change the state gives no
  event. (Until 2026-11-24 a `hw.input` could give an edge a second time.)
- **Pin state (proposal for format v1.4, agreed):** every `gpio` trace event
  and every pin in the snapshot's `pins` block carries `mode` (`output`,
  `input`, `af`, `analog`, from MODER), `pull` (`up`, `down`, `none`) and
  `level`: 0 or 1 when the pin is driven (push-pull output, open-drain output
  low, an input pulled up or down, or an input driven by `hw.input`), `"z"` when
  nothing drives it (analog mode, an input without pull, a released open-drain
  output without pull), `null` for an alternate-function pin the emulator does
  not model at pin level. A change of mode or pull alone is also an event. The
  snapshot's existing keys keep their place and use the same level values.
- `hw.input {pin, level}`: PH6, PH3, PH4 only (his/85 PTT and key inputs); the
  emulator drives the port input, edges reach EXTI; other pins
  `"pin not offered: <pin>"`.
- `power.cycle`: the core stops, power goes off and on: flash keeps its
  contents (both banks are dumped from the running emulator and loaded into
  the new one), RAM does not; the image boots through the run's reset path.
  The bridge, the control socket and an active trace continue; the trace gets
  a `reset` event with cause `power`.
- `power.cut {at_us}`: at emulated time `at_us` (microseconds since boot, the
  trace time base; a time in the past cuts at once) the core stops at once,
  then power returns as with `power.cycle`. The reply gives the cut time.
  Whatever the image wrote to flash before the cut stays; the flash
  programming interface is Renode's `STM32H7_FlashController`, not yet checked
  against RM0468 (a self-test of erase and program comes before the first
  update-path test).
- `link.set {speed: 0|10|100}`: the Ethernet controller's PHY status (link,
  speed); while the link is down, datagrams in both directions are lost.
- `reset.wdt`: the MCU is reset as by an IWDG1 timeout (`docs/IWDG-model.md`):
  RCC_RSR then shows IWDG1RSTF and PINRSTF (plus any flags not yet cleared
  with RMVF), the core boots from 0x08000000; RAM keeps its contents, as on the
  hardware. An active trace gets a `reset` event with cause `wdt` (a software
  reset of the image gives cause `software`).
- Runner options for RE-side checks: `--flash-erase-us N` (sector erase
  duration, `docs/FLASH-model.md`), `--flash-preload ADDR=FILE` (load a file
  into flash before the first boot, e.g. a pre-filled store sector),
  `--pwr-cr3 HEX` (supply configuration locked at power-on), `--no-address`
  (do not wait for a network address), env `G7250_NO_FIXED_PORTS=1` (no fixed
  source ports for hosts[0], for runs without spec tests that need them).
- `ctrl.set {present|absent|silent}`: present is the state at power-on and the
  put-back; in all three states the Main's interlink receives no bytes (no
  Control unit is emulated in product runs).

The agent inside the emulator is `models/csharp/G7250BenchAgent.cs` (SPI1
observer with latch inputs, pin reads, input driving, emulated time).

## Time scale (G7250_TIME_SCALE, uncounted studies only)

Off by default. Unset, empty or 1, the boot script is unchanged (tests/baseline/time_scale_check.py) and the
emulation is paced to real time as before. With `G7250_TIME_SCALE=s`, s > 1, the boot script sets
`sysbus.spi1.agent TimeScale s`, the endpoint states it as `emulator.time_scale` s (and the top-level `time_scale`;
tb 3f9f6f5 reads the emulator block first), and run-info.json records `time_scale` with "a speed study, not a counted
run" in its line. A value below 1, above 16 or not a number stops the run:

- Renode 1.17 has no time scale; the agent keeps AdvanceImmediately on and a timer on the machine's clock (every
  5 ms of emulated time) sleeps the emulation while emulated time is ahead of s times the host time since its base.
- Where the emulation lags by more than 50 ms the base moves up: it runs at s or slower, never in bursts.
- A time.advance sets the pacer aside; at its end the base is taken afresh. The host stopwatches are not touched.
- The agent's `pace` command answers its scale and how often it slept and rebased.
- Self-test T-EMU-49 (its own list, `tests/fakebench/pacer-selfcheck.json`, on `idle_test.elf` with `--no-address`:
  SysTick at 1 kHz and WFI, no network, so the emulation can run ahead of real time): the radio time runs at the endpoint's time_scale within 5 %,
  before and after a time.advance; at 1 it is the proof that the default is unchanged. net_test busy-polls and runs
  at about 0.3 of real time on m5 (2 Dec), so it cannot show a scale; fw/v2 189be1f runs at 1.0 paced and about 4.5
  unpaced, idle or polled by the bench, which is the ceiling of any scale there.
- Used only in uncounted studies, never in a counted run or the quiet part, until the coordinator says otherwise;
  a scaled soft part also needs the bench to read time_scale (tb).

## Executed instructions (G7250_INSN_LOG, uncounted studies only)

For the clock-slowdown watch item (2026-12-06): with `G7250_INSN_LOG=<file>` in the environment of
`product_run.py` (or `lane/serve.sh`), the bench agent appends one line every 250 ms of host time:
`<unix ms> <emulated us> <executed instructions>`, and the runner offers the diagnostic fixture `insn.count`
(`{t_us, instructions}`). Both only read: the guest and its clock run as without them. Per interval, emulated us
per host ms is the clock's rate, and instructions per emulated us the guest's work: a slow stretch at the same
instructions per emulated us is the host; at more, the guest. Never set in a counted run. T-EMU-68, smoke step [18].

## Self-check

`tests/fakebench/` is a stand-in bench with the same command line and output
(RE-side scaffolding), run against the own program
`firmware-tests/bench/net_test.c` (sets the safe state, brings up the CH394,
echoes UDP on 1024): UDP echo, the outside host, limited broadcast,
hw.observe, hw.trace with hw.input edges, one event per change while the image
changes the same pin (T-EMU-32), an ECC mark in force at once after an MCU
reset (T-EMU-33), a refused pin, power.cycle with the
reset event, plus a host-only test and a missing fixture that skip.
`m1_smoke.sh` runs it as step [7].

A pipeline check with the real test bench (tb/v1.1 6db1746, unpacked into
`.private/tb/`) against the same program ran end to end; its tests fail or
error there because that program does not speak the product protocol.

## Known gaps

- SPI6 through the BDMA: done in step 1g (`docs/SPI-model.md`,
  `docs/BDMA-model.md`); SPI1 and SPI2 still use Renode's model (polled).
- `link.set`, `sensor.set` and the later fixtures, above.
