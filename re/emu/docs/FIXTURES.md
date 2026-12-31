# Bench-interface fixture reference

What each fixture of the emulator's fixture server takes, answers and refuses, as the code holds it
(harness/g7250emu/benchnet.py, `FixtureServer.handle`; the code wins where this text differs). Bench-interface
text only: no pin maps and no register maps. Checked by `tests/baseline/fixtures_doc_check.py` (no emulator).

**A call** is one JSON line on the control socket, `{"op": <name>, "args": {...}}`. **The answer** is
`{"ok": true, "value": {...}}` (some fixtures give `ok` true with no `value`), or `{"ok": false, "error": <text>,
"carried_out": false|"unknown"}`. `carried_out: false` means nothing was done and a retry is safe; `"unknown"`
means it may have been done, fully or partly (an emulator request not answered in time, `time.advance` running out,
a handler that failed after its first step): no blind retry. Refusal texts the emulator itself gives are passed on
with their "err " prefix removed. A bench call that arrives while the runner power-cycles waits up to 20 s for the
new emulator; one that cannot get it answers "emulator not ready ...: not carried out". A handler that raises
answers "bad request: <text>".

**agent_timeout_s** (2026-12-27, tb's T-A3-13): any call may carry `"agent_timeout_s": <number from 1 to 25>` in
its args. The runner removes it before the fixture sees the call and waits that many seconds for each emulator
request the call makes (default 10 s, or the job's `G7250_AGENT_ASK_S`). Any other value (0, above 25, a boolean,
a string, null) answers "agent_timeout_s must be a number from 1 to 25, not ...", not carried out. A call that used
it, and a job that set the env, are named in the result's `emulator.agent_timeout`.

**What a run offers**: the endpoint's `fixtures` list names the fixtures of this run (`net.endpoint` gives the same
endpoint), and `fixture_options` names each fixture's options (below under Options). Some fixtures are offered only
in some tests: `cpu.fault` only for a test whose list entry has the need `cpu.fault` (testlist_run.py maps the
emulator's fault stub memory only then; a per-list boot maps it when any test of the list needs it; without it
cpu.fault is left out of `fixtures`), `cpu.stall` (2026-12-22) likewise only for a test that needs `cpu.stall` (the
same stub memory); since 2026-12-22 both are offered per test also in a per-list boot (a test without the need gets
neither in `fixtures`, and its arming call is refused, not carried out), and `log.corrupt` only when the runner was started with the env
`G7250_LOG_RING`. A test that needs a fixture not offered is skipped with `fixture:<name>`. A name not handled
answers "fixture not offered: <name>".

## `hw.observe`

- Arguments: none.
- Answer: the safe-state snapshot: `t_us`, `pins` (each watched pin, keyed by the pin name as the cleared HIS names
  it, with `mode`, `pull`, `level`: 0, 1, "z" or null), the last frame latched into each of the two serial chains,
  `atu_latch_writes`, `pa_dac` (the PA DAC words, null if never written, its reset line, and since 2026-12-08
  `bias_nonzero_ever`: a bias channel 2, 7 or 8 latched non-zero since power-on), `tr_lines` and the
  further lines of the HIS's safe-state list.
- Refusals: "emulator not ready".
- Limits: Limit: a pin in alternate-function use has level null (not modelled at pin level).

## `hw.trace`

- Arguments: `action` "start" or "stop"; with start, `pins` (a list of pin names as the cleared HIS names them,
  default none beyond the watched ones).
- Answer: start `{file, t_us}` (t_us the emulated start time; replayed boot events lie before it); stop
  `{events, dropped, file}`.
- Refusals: "hw.trace needs action start|stop"; "emulator not ready"; the emulator's own text.
- Limits: Limit: pins are sampled every 50 us of emulated time outside the boot phase (latch edges and serial
  frames exact); a trace continues across a power cycle into the same file.
- The FPGA bus's service entries (2026-12-11, fw-m4's question through the coordinator), in every trace:
  `{kind: "drdy_late", edge_t_us, delay_us, edges_missed, pc_edge, pc_read}` when the image's first RX read command
  (0x04) after a sample-ready edge comes more than 31 us after the oldest edge it has not served yet (edges_missed:
  the later edges in that run; a pause in the image's reading, such as a stop, shows as one entry with a long
  delay); pc_edge is the core's program counter when that edge was raised, at the emulator's timer granularity (not
  the exact instruction), pc_read the program counter at the read command. `{kind: "fpga_frame", len, hex,
  rate_index}` at each 0x01 configuration frame (rate_index = byte 18 bits 7:6, HIS 80 PROBABLE
  since his/next 4333c01a; until then the model read byte 23's low 2 bits). At most 500 entries of each kind per MCU reset. The 31 us limit can be set for a run by the environment
  variable G7250_DRDY_LATE_US (1 to 100000 us; e.g. 20.8, one DRDY period); not for a counted run.
- A software reset's request (2026-12-12, fw-m3's panic on the emu-keys build): a `{kind: "reset", cause: "software"}`
  event also carries `req_pc`, `req_lr`, `req_sp` (the core at the image's write of SYSRESETREQ to the system control
  block's reset register, at the emulator's block granularity) and `stack_code` (up to 8 code addresses found in the
  64 words above `req_sp`: candidates for the call chain, not a proven backtrace).
- SPI1 bytes (2026-12-13): `{kind: "spi_byte", bus: "SPI1", data}` for every byte the image sends on SPI1, in every
  trace. The `spi` event with the whole transfer comes only when the image gives the transfer a length and it is
  reached: the emulator's SPI1 never ends a transfer without one, so such a transfer (the image's chain A frames)
  shows only as `spi_byte` events.
- ADC1 conversions (2026-12-13, fw-m3's question on T-A3-73 through the coordinator): with the environment variable
  G7250_ADC_TRACE=1 (a probe run, not a counted one), `{kind: "adc_conv", channel, sq1_at_start, rank, value,
  written, keyed_only, rf_on, key, bias_nonzero, chain_a_last}` per conversion: the channel converted and the one
  in the first sequence slot when the image started the conversions, the result (written false: it did not reach
  the data register, an overrun the image's setting keeps out), whether the channel holds a keyed-only value from sensor.set, and at that moment the
  emulator's RF on (the condition a keyed-only value reads under), the key (chain A's last latched frame has bit 7
  set with its output enable low), a bias channel non-zero, and chain A's last latched frame. At most 20000 per MCU
  reset.

## `hw.input`

- Arguments: `pin` (a pin name as the cleared HIS names it; only the HIS's PTT and key inputs), `level` 0 or 1.
- Answer: `ok` true, no value.
- Refusals: "level must be 0 or 1"; "pin not offered: <pin>" for any other pin; "emulator not ready".
- Limits: Limit: a call that does not change the pin's state gives no trace event.

## `ctrl.set`

- Arguments: `state` "present" (the state at power-on, and the put-back at a test's end), "absent" or "silent".
- Answer: `ok` true, no value.
- Refusals: "state must be present|absent|silent" (another state, no state, or another argument).
- Limits: Not delivered: no Control unit is emulated; in all three states the Main's interlink receives no bytes,
  so "present" is the boot's state by name only (a Control unit that answers is not modelled).

## `time.scale`

- Arguments: not callable; a capability name. The endpoint carries `time_scale` (1.0; a timed run may state
  another value through the runner's env `G7250_TIME_SCALE`).
- Answer: none (read `time_scale` from the endpoint).
- Refusals: a call answers "fixture not offered: time.scale".
- Limits: Limit: the scale is fixed for the run; there is no call to change it.

## `eth.frame`

- Arguments: `dst` "own" (the radio's MAC as the endpoint names it), "other" (a unicast MAC not the radio's),
  "broadcast" or "multicast"; `ethertype` an integer 0x0600..0xFFFF (default 0x88B5); `len` 60..1514 (default 60);
  no other argument.
- Answer: `{dst (the MAC used), ethertype, len}`.
- Refusals: "dst own|other|broadcast|multicast, ethertype 0x0600..0xFFFF, len 60..1514"; "no bridge"; "emulator
  not ready (the chip's link is not up)".
- Limits: Limit: a runner self-check fixture, named under `self_check_fixtures`, not in the format until the bench
  asks; one frame to the chip's raw-frame socket, recorded in eth.log.

## `model.state`

- Arguments: `peripheral` (a peripheral name, e.g. `sysbus.flashtiming`).
- Answer: `{fields}`: every instance field of the model by reflection, as text (numbers, flags and strings as
  values; arrays and collections as their count and a stable hash; timers as enabled, limit and value; output lines
  (GPIO) by their level; links to the
  machine, other peripherals, locks, threads and streams by kind only).
- Refusals: "peripheral must be a peripheral name such as sysbus.flashtiming"; "no peripheral <name>"; "emulator not ready".
- Limits: Limit: a runner self-check fixture (the in-process reset study), not in the format; the field names are the
  emulator's own and change with its code.

## `model.poweron`

- Arguments: `peripheral` (a peripheral name; the models with a power-on copy are listed in
  G7250BenchAgent.PowerOnModels; T-EMU-51 to -63 check them).
- Answer: `{same, differs}`: whether the model's model.state is, after its power-on reset, the same as before the
  machine first started, and the first fields that differ (as before the start).
- Refusals: "peripheral must be a peripheral name such as sysbus.flashtiming"; "no pristine copy of <name>";
  "emulator not ready".
- Limits: Limit: a runner self-check fixture (the in-process reset study), not in the format; it halts the core and
  leaves the machine halted (a test that uses it ends with a power.cycle).

## `model.timebase`

- Arguments: `us` ("now", or a number >= 0).
- Answer: `{base_us}`: the time base set on the agent and every model with a power-on copy; "now" takes the
  machine's emulated time as it is, so each model's clock (hw.observe, the logs' t_us) reads 0 from there; 0 puts
  them back on the machine's time.
- Refusals: "us must be \"now\" or a number >= 0"; "emulator not ready".
- Limits: Limit: a runner self-check fixture (the in-process reset study), not in the format; Renode's built-in models
  keep the machine's time (their clocks are relative), the CPU's registers are untouched.

## `net.broadcast`

- Arguments: not callable; a capability name. The endpoint's `broadcast` block gives the limited and directed
  broadcast and where to send each.
- Answer: none (read the endpoint).
- Refusals: a call answers "fixture not offered: net.broadcast".
- Limits: Limit: broadcast send-to addresses only for the radio ports the endpoint lists.

## `net.hosts`

- Arguments: not callable; a capability name. The endpoint's `hosts` list gives each simulated host's `ip`,
  `in_subnet`, `bind` and `ports` (hosts[0] also `fixed_ports` when they were free at the start).
- Answer: none (read the endpoint).
- Refusals: a call answers "fixture not offered: net.hosts".
- Limits: Limit: the hosts are the 20th and 21st host address of the radio's subnet, moved only when the radio
  moves to another subnet.

## `net.outside`

- Arguments: not callable; a capability name (format v1.11): the last `hosts` entry has `in_subnet` false
  (10.99.0.20, or 192.0.2.20 when that is in the radio's subnet) and reaches the radio by connect and both broadcasts.
- Answer: none (read the endpoint).
- Refusals: a call answers "fixture not offered: net.outside".
- Limits: none known.

## `power.cycle`

- Arguments: none.
- Answer: `ok` true, no value, once the new emulator runs (emulated time above 0).
- Refusals: none of its own (the common "emulator not ready"/carried_out answers).
- Limits: Limit: power goes off and on by starting a new emulator: flash is kept, RAM is not (AXI SRAM and DTCM get
  a fixed-seed pattern); net.log, key.log and an armed cpu.fault end with it. It can take 4 to 10 s on a loaded host.

## `power.cut`

- Arguments: one of: `at_us` (integer >= 0, emulated us since boot; a past time cuts at once);
  `after_flash_words` (integer >= 1); `during_erase` (number 0..1, the fraction of the next erase); `at_address`
  (a flash address, integer or string); or `during_erase` / `after_flash_words` with `at_power_on: true` (armed for
  the next power-on); or `{clear: true}`.
- Answer: at_us `{at_us}`; after_flash_words, during_erase, at_address `ok` true, no value; at_power_on
  `{during_erase|after_flash_words, at_power_on: true}`; clear `{cleared: [the args of each cut dropped]}`.
- Refusals: "at_us must be a non-negative integer (emulated us since boot)"; "after_flash_words must be a positive
  integer"; "during_erase must be within 0..1"; "at_power_on must be true"; "at_power_on takes during_erase or
  after_flash_words, not at_us or at_address"; "at_power_on takes one of during_erase and after_flash_words";
  "clear must be true and alone"; "emulator not ready".
- Options: `clear` (drops the cut armed in this boot and an at_power_on cut; no power cycle, no clock move).
- Limits: Limit: a new power.cut replaces one still armed (an at_power_on cut is replaced only by another
  at_power_on); a cut not fired is dropped at the power cycle that ends its boot; an interrupted erase is modelled as
  linear progress (a hypothesis). Every call and its outcome is in fixture-log.jsonl.

## `reset.wdt`

- Arguments: none.
- Answer: `ok` true, no value, once the reset has happened (waits up to 30 s).
- Refusals: "emulator not ready"; the emulator's own text.
- Limits: Limit: an MCU reset as by a watchdog timeout; RAM keeps its contents.

## `link.set`

- Arguments: `speed` 0, 10 or 100 (0: link down).
- Answer: `ok` true, no value.
- Refusals: "speed must be 0, 10 or 100"; "emulator not ready".
- Limits: Limit: a change between two speeds goes through auto-negotiation: the link is down at once and up at the
  new speed 1.5 s of radio time later (IEEE 802.3 clause 28, break_link_timer 1200 to 1500 ms; public standard, not
  measured on this unit; the runner's G7250_LINK_RENEG_US sets it, 0 gives the one-step change). Down (0), and up from
  down, at once. While down, datagrams both ways are lost.

## `dhcp.server`

- Arguments: not callable; the capability name of the bridge's DHCP server, whose operations are the dhcp.* calls.
- Answer: none.
- Refusals: a call answers "fixture not offered: dhcp.server" (or "no network bridge" when there is no bridge).
- Limits: Limit: the server is off until dhcp.start or dhcp.offer.

## `dhcp.start`

- Arguments: optional `server`, `address`, `netmask`, `router` (dotted IPv4 strings), `lease_s` (integer).
- Answer: `{running, server, address, lease_s, nak_next, binding}` (also for dhcp.stop, offer, nak and expire).
- Refusals: "no network bridge"; "bad arguments: <text>" (an address that does not parse, a lease that is no integer).
- Limits: Limit: defaults server and router 192.168.73.1, address 192.168.73.10, /24, lease 3600 s.

## `dhcp.stop`

- Arguments: none.
- Answer: the server state as for dhcp.start, `running` false.
- Refusals: "no network bridge".
- Limits: none known.

## `dhcp.offer`

- Arguments: as dhcp.start.
- Answer: the server state as for dhcp.start, `running` true.
- Refusals: "no network bridge"; "bad arguments: <text>".
- Limits: Limit: the same as dhcp.start (configure and run); it does not send an offer by itself.

## `dhcp.nak`

- Arguments: `count` (integer, default 1).
- Answer: the server state, `nak_next` the count.
- Refusals: "no network bridge"; "bad arguments: <text>".
- Limits: Limit: the next `count` requests are answered with NAK.

## `dhcp.expire`

- Arguments: none.
- Answer: the server state, `binding` null.
- Refusals: "no network bridge".
- Limits: Limit: the server forgets the lease; the client is not told, a renewal gets NAK.

## `dhcp.log`

- Arguments: none.
- Answer: `{messages}`, every DHCP message both ways.
- Refusals: "no network bridge".
- Limits: Limit: kept across power cycles; a message's emulated time is near its arrival (`t_us_approx`).

## `net.endpoint`

- Arguments: none.
- Answer: the whole endpoint, with the runner's own keys (`minor`, `usart1_timed`, `flash_timing`, `time_scale`
  when set).
- Refusals: "no bridge".
- Limits: Limit: cpu.fault is left out of its `fixtures` in a test without the stub memory.

## `net.log`

- Arguments: `action` "start", "read" or "stop"; `from` (integer, default 0).
- Answer: the emulator's page: entries (`t_us`, `dir`, `socket`, `radio_port`, `peer`, `len`, `head`), `count`,
  `next`, `dropped`; at most 5000 entries a page, 100000 kept.
- Refusals: "action must be start|read|stop"; "emulator not ready".
- Limits: Limit: lives in the emulator's chip model, so a power cycle ends it (the new emulator's log is off until
  started).

## `key.log`

- Arguments: `action` "start", "read" or "stop"; `from_key`, `from_hp`, `from_rf` (integers, default 0).
- Answer: the emulator's page: key changes (with the four T/R levels and whether a bias channel is non-zero),
  `hp` datagrams (`seq`, `b4`, `b5`) and `rf` changes (`t_us`, `on`), with `count_key`, `count_hp`, `count_rf`,
  `next_key`, `next_hp`, `next_rf`, `dropped`.
- `rf` (2026-12-20, the coordinator for tb's T-A3-81 and spec f4b990b6): the image's RF on and off as the emulator
  sees them, the same RF state as rf.log's `rf`: `on` 1 when the key is 1 and the drive output is above 0; `on` 0 at
  the first of the drive back to 0 (the image's RF off), the key back to 0, or the drive's reset. Checked at each key
  latch, each write of the key's enable port and each drive or bias word latched or reset while the log runs. Start
  takes the present state as the base and writes no entry for it. An image that never keys leaves the list empty.
- Refusals: "action must be start|read|stop"; "emulator not ready".
- Limits: Limit: "key" is the bench's choice from the HIS (chain A's key bit with its output enabled); `rf` is the
  emulator's model of RF from the drive word, not a measured RF output; `rf` shares the cap (100000) and `dropped`
  with `key`; a power cycle ends the log.

## `cw.log`

- Arguments: `action` "start", "read" or "stop"; `from` (integer, default 0).
- Answer: start `{t_us}`; read and stop `{t_us, count, dropped, next, entries}`. Entries `{t_us, mark, n, fw_us,
  resets}`, one per store of the emu-keys build's CW element word (docs/PRODUCT-RUNNER.md, "Emulator identity"):
  `t_us` the radio time of the store (the evidence), `mark` 1 an element's start and 0 its end, `n` the element
  number (mod 128, from the image's start), `fw_us` the firmware's own us uptime (mod 2^24, a cross-check only),
  `resets` the MCU resets of this emulator before the store.
- Refusals: "action must be start|read|stop"; "emulator not ready".
- Limits: Limit: only the stores the CPU makes while the log runs, at most 20000 (then `dropped`); the word reads 0;
  an image that never stores it (every build but emu-keys from fw/v2-m3 685de7c1) leaves the log empty; a power
  cycle ends the log.

## `eth.log`

- Arguments: `action` "start", "read" or "stop"; `from` (integer, default 0).
- Answer: start `{t_us}`; read and stop `{t_us, count, dropped, from, next, entries}` (raw frames of socket 0: `t_us`,
  `dir`, `len`, `dst`, `src`, `ethertype`, `arp` or `hex`, `boot`).
- Refusals: "emulator not ready"; "action must be start|read|stop".
- Limits: Limit: kept across power cycles; at most 100000 entries over all boots, more counted as dropped.

## `arp.peer`

- Arguments: `action` "set" (`ip`, `mac`?, `answer_probe`? bool, `defend`? bool), "announce" (`ip`, `count`?
  integer >= 1, default 1, `mac`?), "clear" (`ip`? or all).
- Answer: set and clear `{peers}`; announce `{t_us, count}`.
- Refusals: "no bridge"; "action must be set|announce|clear"; "answer_probe and defend must be true or false";
  "count must be an integer of 1 or more"; "emulator not ready"; "bad arguments: <text>" (an ip that does not parse).
- Limits: Limit: announcements 2 s of radio time apart (an emulator choice); default MAC 02:00:00:00:99:<last byte of
  ip>; peers kept by the bridge across power cycles.

## `ip.conflict`

- Arguments: `action` "raise", or "auto" with `on` (bool).
- Answer: raise `{t_us, already_set}`; auto `{auto}`.
- Refusals: "on must be true or false"; "no bridge"; "emulator not ready"; "action must be raise|auto".
- Limits: Limit: raise sets the chip's address-conflict flag now; auto sets it when a peer's ARP frame names the
  radio's own non-zero address with the link up (an emulator assumption of format v1.6).

## `net.inject`

- Arguments: `host` (index into the endpoint's hosts, default 0), `from_port`, `to_port` (integers), `at_us` (list of
  offsets >= 0 from now), `payloads` (list of hex strings, as many as offsets).
- Answer: `{t_us}`, the list of placing times.
- Refusals: "emulator not ready" (also with no hosts yet); "bad arguments: <text>"; "bad arguments: at_us and
  payloads must match, offsets >= 0".
- Limits: Limit: exact in emulated time; the datagram takes the bridged receive path and is marked `injected` in
  net.log.

## `duc.feed`

- Arguments: `from_port` (the source port on the host), `rate_ksps` (48, 96, 192 or 384), `amp` (0 to 1 of full
  scale); optional `host` (index into hosts, default 0), `to_port` (default 1029), `tone_hz` (default 0), `seq_start`
  (default 1); or `{stop: true}`; or, on the running feed, `{pause_us: N}` (alone, 1 to 10000000) or `{ahead: n,
  spacing_us: S}` (together, n 1 to 64, S 0 to 100000).
- Answer: start `{t_us, period_us}`, the radio time of the first packet and the period (240 samples at the rate:
  1250 us at 192 ksps); stop `{count, last_seq, t_us}`; pause `{t_us, resume_us, next_seq, period_us}`; ahead
  `{t_us, last_us, first_seq, last_seq, period_us}`.
- Pause (2026-12-26, tb through the coordinator, for T-B10-58's drain): from the call's radio time t_us the feed sends
  no packet for N us; at resume_us = t_us + N it sends the next packet (next_seq, the sample index going on, nothing
  skipped), then one every period from there. Ahead: n packets more at t_us, t_us + S, ... last_us, each on the next
  sequence number and the next 240 samples (S 0: all n at t_us); the regular packets keep their own times, so the feed
  then runs n packets further ahead, without a stop. A regular packet due inside the run of extras goes out at its
  own time with the next number, so the sequence stays contiguous; last_seq is first_seq + n - 1 when none falls
  inside (net.log has each packet's number and time). One pause or ahead run at a time; stop cancels a pending one.
- Refusals: "emulator not ready"; "unknown arguments [...]"; "bad arguments: <text>"; "rate_ksps must be 48, 96, 192
  or 384"; "stop must be true and alone"; "running: stop first" (a second start, a paused feed included); "pause_us
  must be alone"; "pause_us must be 1 to 10000000"; "ahead and spacing_us together, nothing else"; "ahead must be 1
  to 64, spacing_us 0 to 100000"; "not running" (pause or ahead with no feed); "busy: a pause or ahead in progress".
- Limits: Limit: the emulator makes a DUC0 feed on its own radio clock (tb 2b43eeea's packet, 1444 bytes: the sequence
  as 4 bytes most significant first, then 240 samples of I then Q, each a signed 24-bit value most significant first;
  I is amp times full scale (2^23 - 1) truncated, Q 0; with tone_hz above 0, cosine and sine of the sample index from
  the first packet). Each packet takes the bridged receive path as from that host and port, at an exact radio time,
  marked injected in net.log as net.inject's. It runs until stop or a power cycle or cut; name and shape proposed.

## `duc.fifo`

- Arguments: `action` "start", "read", "log" or "stop"; with start, `rate_ksps` (number above 0, at most 10000;
  default 192); with log, `from` (integer, default 0).
- Answer: start, read and stop: `{t_us, queued_samples, queued_us, written_samples, drained_samples, underflows,
  overflows, draining, empty_hold, rate_ksps, depth_samples, running}` (stop: the last state, running false); log:
  `{t_us, count, dropped, from, next, entries}`, each entry `{t_us, event, queued}` with event "start" or
  "start_keyed", "drain_start", "drain_stop", "underflow", "resume", "level" (at most one each 1 ms of radio time
  while samples arrive) or "stop"; at most 5000 entries a page, 20000 kept.
- Refusals: "action must be start, read, log or stop"; "unknown arguments [...] for <action>"; "rate_ksps must be a
  number above 0 and at most 10000"; "from must be an integer 0 or more"; "not started" (read, log or stop before
  a start, or read after a stop); "the supply is cut"; "emulator not ready".
- Limits: Limit: read-only for the image: the emulator only counts and drains, the image sees no difference (no
  status, no stall). It starts empty at start and counts the DUC I&Q samples the image passes on to the FPGA from
  then on. MODEL ASSUMPTIONS, not hardware facts (the hardware facts give no transmit FIFO, no DUC rate and no drain
  rule; the coordinator's choices, 2026-12-19): depth 1048576 samples (5.46 s at 192 kS/s, so the model never
  overflows first; a sample into a full FIFO counts as an overflow and is dropped); one sample is 6 bytes of one
  transmit I&Q write (two 24-bit values), whole samples only; the drain runs from the key latch (key.log's key 1)
  at rate_ksps (192 by default: the protocol's DUC stream rate, the rate of duc.feed) and stops at the key's end;
  empty while draining: one underflow counted, the drain holds and resumes with the next sample. While it runs the
  key latch is watched as for key.log. A power cycle or cut ends it. Name and shape proposed (tb's T-B10-58,
  spec 0145 (c)).

## `bus.load`

- Arguments: `action` "start" or "read", no other argument.
- Answer: start `{t_us}`; read `{t_us, window_us, net_bus_busy_us, share}`: the time the network chip's bus carried
  frames since start (each frame its bits over the bus clock the image set, as the emulator's bus timing charges it), the window of
  radio time since start, and their ratio.
- Refusals: "emulator not ready"; "action must be start|read, no other argument"; "the network bus is not timed
  (G7250_SPI6_TIMED=1 needed)"; "not started" (a read before any start).
- Limits: Limit: only with SPI6 timing (G7250_SPI6_TIMED=1, which slows the emulation about tenfold); without it the
  bus costs no radio time, so the fixture refuses rather than answer an idle bus. The share counts the frames on the
  bus, not the chip's own internal work.

## `time.wait`

- Arguments: `us` (integer).
- Answer: `{t_us}`, emulated now.
- Refusals: "emulator not ready"; "bad arguments: <text>" (no or bad `us`).
- Limits: Limit: an emulator request with a 620 s timeout; past it the answer is carried_out "unknown".

## `sock.log`

- Arguments: `action` "start", "read" or "stop"; `from` (integer, default 0); `writes` (bool, default false, with start
  only; 2026-12-06, B2.3-l and B2.3-m).
- Answer: start `{t_us}`; read and stop `{t_us, count, dropped, from, next, entries}`. Entries: OPEN and CLOSE `{t_us,
  socket, action, port, mode, mr, boot}`, an OPEN also `rxbuf` and `txbuf` (the buffer sizes in KB in force at it);
  with writes, `{t_us, socket, action: "WRITE", reg, value, boot}` for every image write to Sn_MR (`mr`, the byte),
  Sn_PORT (`port`, the 16-bit value, at the write of its low byte), Sn_RXBUF_SIZE (`rxbuf`) and Sn_TXBUF_SIZE
  (`txbuf`, KB), a write of the value already in force included; and (2026-12-13) `{t_us, socket: null, action:
  "WRITE", reg, value, boot}` for the image's write of the last byte of the gateway (`gateway`), the subnet mask
  (`subnet`) and the source address (`source_ip`), `value` the address as "a.b.c.d", on the same clock as OPEN and
  CLOSE.
- Refusals: "action must be start|read|stop"; "writes must be true or false, with start"; "emulator not ready"
  (start); "sock.log not started" (read before a start).
- Limits: Limit: kept across power cycles, writes included (until a stop or a start without it). The run folder
  keeps each read and stop with its whole answer in the test's fixture-log.jsonl (op sock.log; 2026-12-07). T-EMU-74.

## `gpio.force`

- Arguments: `pin` (a pin name as the cleared HIS names it); `target` "idr" (the default; the level
  is held), "odr" (written once) or "moder" (written once, with `mode`); `level` 0, 1 or null (release) for idr and odr, or
  `mode` input, output, af, analog or null for moder; `from_us`, `duration_us` (integers, emulated time);
  `at_power_on: true` (idr only) to hold the level from the next emulator's start.
- Answer: `{pin, target, level|mode, t_us}`; at_power_on `{pin, target, level, at_power_on: true}`.
- Refusals: "bad arguments: at_power_on only for target idr"; "emulator not ready"; "bad arguments: mode
  input|output|af|analog|null"; the emulator's own text (an unknown pin).
- Limits: Limit: odr and moder are one write the image may re-apply; a held input survives reset.wdt and is
  released by level null or power.cycle.

## `dac.force`

- Arguments: `channel` 2, 7 or 8 (a PA bias DAC channel); `value` (integer 0..1023, the DAC is 10-bit, or null to
  restore the image's last word); `from_us` (integer, default 0); `hold` (bool, default false; 2026-12-06).
- Answer: `{channel, value, t_us}`, with `hold: true` when held.
- Refusals: "emulator not ready"; "bad arguments: channel 2|7|8"; "bad arguments: value 0..1023 (10-bit DAC) or
  null" (before 2026-12-06 the low 10 bits were taken: 0x800 wrote 0); "bad arguments: hold true or false, with a
  value"; the emulator's own text.
- Limits: Limit: a simulated firmware fault on the output word; trace event `dac_force`. Without hold it is one write
  the image's next latch of that channel replaces; with hold the word stays against later latches (they are kept as
  the image's own) until `value: null`. The DAC's reset clears the outputs only at the edge that asserts it; a
  word forced while the reset stays asserted is not held at 0. T-EMU-20, T-EMU-72.

## `time.advance`

- Arguments: `us` (integer, default 0).
- Answer: `{t_us}`.
- Refusals: "emulator not ready"; "advance timed out at <t> us" (carried_out "unknown").
- Limits: Limit: skips idle time to the next timer event; the gain depends on how much the image idles; at most
  3600 s of wall time; the bench sends nothing but net.inject meanwhile. Limit: at its end the emulation goes on at
  real time from where the advance ended (the host clock it paces against is caught up, before advance-immediately
  is switched off). Twice on 2026-12-01 a clock stood still after a long advance under load, not reproduced since
  (T-EMU-46 checks the clock goes on); catching up after switching it off froze every long advance (f9aee37,
  reverted).

## `console.log`

- Arguments: `action` "start", "read" or "stop"; `from` (integer, default 0).
- Answer: start `{t_us}`; read and stop `{t_us, count, dropped, from, next, entries}` (at most 5000 a page).
- Refusals: "action must be start|read|stop".
- Limits: Limit: the console is not timed at its baud rate (`usart1_timed` false in the endpoint); `t_us` is null
  with no emulator.

## `flash.log`

- Arguments: `action` "start", "read" or "stop"; `from` (integer, default 0).
- Answer: start `{t_us}`; read and stop `{t_us, count, dropped, from, next, entries}` (erase, bank_erase, program,
  option_write, ecc, corrupt entries with `boot`).
- Refusals: "action must be start|read|stop".
- Limits: Limit: runs from power-on; start moves the read origin; a program entry ends at a pause over 1 ms. A
  program entry is found by the bytes that changed: a cut at a word that already held the data written (no byte
  changed) has `address`, `sector` and `torn` null and `unidentified` true (2026-12-13), and no word is torn.
  Since 2026-12-13 each such word is named by the flash controller's write-buffer address: an entry of its own
  with `same_data` true (all ones over erased cells, or the same data again), a cut at it too, torn null.
  A program over a word that is not virgin (other data over programmed data) is an entry of its own with
  `overwrite` true and `ecc` "double": the word keeps old AND new and reads with a double ECC error until an
  erase (RM0468 Rev 3, 4.3.9; 2026-12-13). The same data again changes nothing and gives no entry.

## `flash.timing`

- Arguments: `erase_us` (integer >= 0, or null for the datasheet durations); `program_us` (only 0 or absent).
- Answer: `{erase_us, program_us: 0, source}`.
- Refusals: "emulator not ready"; "program_us: the word programming time is not modelled (0 only)"; "erase_us must be
  a non-negative integer or null".
- Limits: Not delivered: the word programming time (0). Limit: erase durations from the datasheet by write size,
  carried over power cycles.

## `flash.fault`

- Arguments: `op` (erase or program), `after` (integer, default 0: operations to let pass), `flag` (an error flag
  name as the format lists it), `never_end` (bool, erase only), `end_after_us` (integer >= 1, erase only, with
  neither flag nor never_end); or `{clear: true}`.
- Answer: `ok` true, no value; clear `{cleared: true|false}`.
- Refusals: "end_after_us must be an integer (us of emulated time)"; "end_after_us must be 1 or more"; "clear must be
  true and alone"; "emulator not ready"; the emulator's own text (a bad op, flag or combination).
- Options: `clear` (drops an armed fault that has not fired).
- Limits: Limit: an erase already taken by a never_end fault is not ended by a clear, only by a reset.

## `flash.ecc`

- Arguments: `address` (a flash address, integer or string; the 32-byte word holding it is marked), `type` "double"
  (default) or "single", `bus_fault` (bool, default false; true only with double).
- Answer: `{address (the word's start, hex), type, in_force, bus_fault?}`; `in_force` false when the mark was not in
  force within 3 s.
- Refusals: "address (integer) and type double|single needed"; "bus_fault is true or false, and true only with type
  double"; "emulator not ready".
- Options: `bus_fault`: every read of a double-marked word is also a bus fault the image must handle (a BusFault, or a
  HardFault while bus faults are not enabled); the return address is the reading instruction; the data still reads
  as stored. Public reference ST RM0468, not checked on this unit.
- Limits: Limit: a read made with faults masked and bus faults set to be ignored (as a store reads) takes no
  exception; its status is set, as on the chip. Not delivered: with bus_fault, the fault address. Not delivered: without bus_fault, any bus fault (only the
  flash's error flags show it). Limit: reads while the image programs, or in the microsecond after, show no error.

## `slot.corrupt`

- Arguments: `slot` 1 or 2; `offset` (integer within the 256 KiB slot); `xor` (byte, default 1); or `restore: true`.
- Answer: `{slot, address, old, new, t_us}`; restore `{slot, address, restored, t_us}`.
- Refusals: "slot must be 1 or 2"; "slot <n>: nothing to restore"; "offset must be an integer within the slot"; "xor
  0 changes nothing"; "emulator not ready".
- Limits: Limit: one byte changed in the array, with no ECC error; restore works across power cycles.

## `ch394.silent`

- Arguments: `boots` (integer >= 0, default 1); or `until_us` (integer >= 0, or null) with `at_power_on` (bool, default
  false) (2026-12-06, B2.3-ae).
- Answer: `{boots}`; until_us `{until_us, t_us}`, or `{until_us, at_power_on: true}`.
- Refusals: "boots must be a non-negative integer"; "boots or until_us, not both"; "until_us must be an integer >= 0 or
  null" (also null with at_power_on, and at_power_on not a bool); "emulator not ready".
- Limits: Limit: for the next `boots` MCU boots the network chip gives no answer; its serial output reads all ones (a
  hypothesis: the level of an absent chip is not in the HIS). With `until_us: T` the same until emulated time T (us
  since this emulator's power-on, hw.trace's clock), MCU resets in between included, INT# inactive; at T the chip
  is as after its own reset (an image that polls it sees it come up). `at_power_on: true`: from the next power-on
  only, T on that start's own clock. `until_us: null` ends a hold at once. A hold without at_power_on ends at a power
  cycle. Unready is an absent chip: the chip's own start-up time is not modelled. T-EMU-75.

## `macraw.fail`

- Arguments: `on` (bool, alone).
- Answer: `{on, was}`.
- Refusals: "on must be true or false, and alone"; "emulator not ready".
- Limits: Limit: every open of the raw-frame socket fails and it stays closed (an emulator choice; the format says
  only "fails to open"); kept across power cycles, gone with the test's emulator.

## `flash.dump`

- Arguments: `address` (a flash address, integer or string), `len` (integer 1..32768, within the bank).
- Answer: `{hex}`.
- Refusals: "address and len (integers) needed"; "refused: the runner was started with --flash-preload"; refused
  below the start of the product image area (the boot area is never read out); "len 1..32768 within the bank";
  "emulator not ready".
- Limits: Limit: no ECC event on the read.

## `flash.fill`

- Arguments: `address` (a flash address in the store sectors, 32-byte aligned), `len` (multiple of 32), `data` (hex,
  repeated over len; erased value without data).
- Answer: `{address, len}`.
- Refusals: "address and len (integers) aligned to 32 bytes needed"; "refused: outside the store sectors"; "data must
  be hex"; "len must be a multiple of the data's length"; the emulator's own text (refused while the image erases
  or programs).
- Limits: Limit: ECC marks in the range go; no flash.log entry; kept over power cycles.

## `reset.flags`

- Arguments: `flags`, a list of names from software, watchdog, pin, power-on, brown-out, window-watchdog,
  low-power (`[]` for none).
- Answer: `{rsr}`, the reset-cause word the next reset shows, as hex.
- Refusals: "flags must be a list of names"; the emulator's "unknown flag <name>"; "emulator not ready".
- Limits: Limit: applies to the next MCU reset only, not a power cycle (which shows the power-on causes).

## `cpu.fault`

- Arguments: one of `at_us` (emulated us since boot) or `in_us` (from now), integers >= 0; `mode` any (default),
  thread or handler; `exception` (2..178, handler only); `within_us` (0..60000000, default 1000000); `faultmask` (only
  1, handler only); or `{read: true}`; or `{clear: true}`. Since 2026-12-08 (tb and fw-m4, T-A3-62) also:
  `next_boot: true` with `in_us` (and the same mode, exception, within_us, faultmask): in_us counts from the next MCU
  reset's boot event on hw.trace; or `on_write: {address, size, count, when}` (address in RAM, integer or hex string;
  size 1..8, default 8; count >= 1, default 1; when "after" (default) or "before"), alone or with `next_boot: true`.
- Answer: arm `{at_us, mode, exception, within_us, stub, faultmask?}` (stub: the emulator's own stub memory); next_boot
  `{next_boot, in_us, mode, exception, within_us, armed_at_us, stub, faultmask?}`; on_write `{on_write: {address, size,
  count, when}, next_boot, mode, armed_at_us, stub}`; read the record (`state` armed, injected, entered, lockup, missed
  or dropped, and what was injected and entered; `entry.t_us`, the emulated time of the fault vector's entry, as
  before); for on_write also `on_write`, `writes_seen`, `store_pc` (the opening store's address) and `pc_precise`; for
  next_boot `next_boot`, `in_us` (null with on_write), `waiting_for_boot`, `boot_t_us` (the boot event it counts from);
  for both `resets_kept`; clear `{cleared, state_before}`.
- Refusals: "cpu.fault not offered in this test: its stub memory is mapped only for a test that needs cpu.fault ..."
  (carried_out false); "mode must be any, thread or handler"; "exception: an exception number 2 to 178, only with
  mode handler"; "within_us must be an integer 0 to 60000000"; "faultmask: only 1, only with mode handler"; "give one
  of at_us (emulated us since boot) or in_us (from now)"; "at_us and in_us are non-negative integers"; "clear must be
  true and alone"; a read whose thread-mode window held only moments with the fault mask set answers ok false,
  carried_out false, with the record. next_boot and on_write: "next_boot must be true"; "next_boot takes in_us (from
  that boot) or on_write, not at_us"; "on_write: {address, size?, count?, when?}"; "on_write takes only next_boot beside
  it (no at_us, in_us, exception, within_us or faultmask; mode any)"; "on_write.address: a RAM address (integer or hex
  string)"; "on_write.size must be 1 to 8"; "on_write.count must be a positive integer"; "on_write.when must be before
  or after".
- Options: `clear` (stops a later sample; does not undo an injection).
- Limits: Limit: the fault is an undefined instruction in the emulator's own stub memory, so the stacked return
  address names the stub, not the image; the mode is sampled every 10 us. Not delivered: bus faults, MemManage
  without an MPU violation, stacking faults, lazy FP stacking, the chip's lockup behaviour (only "the image stops
  until a reset"). The name and shape are this emulator's proposal.
- next_boot and on_write (agreed with tb, 2026-12-08): an arm of either kind not fired yet is kept over MCU resets
  (resets_kept counts them) and dropped only by a power cycle or a clear; the arm is spent at its first fault.
  next_boot with in_us: the time counts from each boot event until the fault is taken, so a reset before in_us has
  passed leaves it armed and in_us counts again from the next boot event. on_write without next_boot counts the
  image's writes from the arm on; with next_boot it counts from the next boot event (again from each later boot until
  the fault is taken).
- on_write: one write is opened by an image store that touches the first byte at address and is complete when every
  byte of [address, address + size) has been written and the store's instruction has completed; the other bytes of
  the same instruction (STRD) or of the following stores (two 32-bit halves) join it, so a 64-bit write counts once
  however the compiler emits it. when "after": the fault comes at the next instruction after the write is complete,
  so the word holds the new value when the handler runs. when "before": the emulator reads the word when its watch
  sees the opening store (before the access), lets that one store complete, then puts the word back as it was and
  takes the fault at the next instruction, before any other instruction runs (a second half is then never written);
  the handler finds the word as it was before the write. The record's store_pc is the opening store's address, the
  injected pc the next instruction's. The stacked return address names the stub, as for every cpu.fault. A write whose first byte is not written first (the high half before the low half) is not
  counted. Writes by DMA are not counted. pc_precise false would mean the core could not name the store's address
  exactly (not seen on this emulator).

## `cpu.stall`

(2026-12-22, name and shape agreed with tb for spec's T-A3-82 and fw-m4's KH1 backstop.)

- What it does: from a moment S the image's thread mode (or, with mode handler, one interrupt handler) makes no
  progress while interrupts, exceptions and every timer keep running. When a 10 us sample sees the mode asked for,
  the core's PC is saved and set, in the emulator's nearest synced state (the machine paused between its time
  steps; the mode is checked again there, and sampling goes on if it has passed), to a loop of two branches jumping to each other in the emulator's own stub memory (the one cpu.fault uses; the record's stub field gives its address); nothing else changes
  (registers, stack, PRIMASK, BASEPRI and the NVIC are the image's). Interrupts preempt the loop and return into it.
- Arguments: one of `at_us` (emulated us since boot), `in_us` (from now), or `on_hp: n` (S right after the image's
  n-th read of a port 1027 datagram since the arm: the CH394's RECV command on a 1027 socket) with `delay_us` (0 to
  9999, only with on_hp); `mode` thread (default; IPSR 0) or handler with `exception` N (2 to 178; IPSR N);
  `within_us` (0 to 60000000, default 1000000: how long after S to wait for the mode, sampled every 10 us as
  cpu.fault does; missed after that); the release, at most one of: `release_on: "pb14_low"` with `release_after_us`
  (0 to 9000; the stall ends that long after the image drives the PA DAC reset line low, HIS 85), `release_at_us` (emulated us
  since boot) or `for_us` (from S); absent: never (until the reset). Or `{release: true}` alone: ends a stall at once;
  `{read: true}`: the record; `{clear: true}` alone: drops an arm not yet taken.
- Answer: an arm `{state: armed, mode, exception, within_us, at_us | on_hp, delay_us, armed_at_us, the release given,
  stub}`; release `{release, state_before}`; read the record: `state` (armed, stalled, released, missed, fired),
  `mode`, `exception`, `at_us` or `on_hp`/`delay_us`/`hp_seen`, `within_us`, `release` and `release_arg_us`,
  `sampling_from_us` (S), `stall_t_us` (the moment the loop was entered), `thread_pc` (the PC saved), `stall_ipsr`,
  `last_hp_read_t_us` (the image's last 1027 read before S), `release_due_us`, `release_t_us`, `pb14_low_t_us` (the
  first drive of the PA DAC reset line low after S, null if none), `reset_t_us`, `sample_us` (1000), `samples_during` and
  `handler_samples_during` (1 ms samples while stalled, and those with IPSR not 0: a measure of the interrupts that
  ran, not a count of entries), `fpga_cmds_after_pb14` (the FPGA model's bus commands by code from that reset-line low to the
  reset, or to the read) and `fpga_reads_after_pb14` (code 0x04), both null without it, `release_tries` (synced
  release attempts, one more for each 10 us the core was in an interrupt and not at the loop), `release_path`
  ("synced" once released, else null), `after_release` (5 samples 200 us apart after the release: t_us, pc, ipsr,
  instr_since_release, halted), `release_rewrites` (times a sample found the core back at the loop and the release was
  written again, at most 3), `stub` (the loop's address).
- One arm, one stall: an MCU reset ends it, state fired if it stalled (reset_t_us set) or missed if it never did; a new
  arm works in the same boot without an emulator restart; a power cycle drops an arm. hw.trace: `{kind: "stall",
  result: stalled | released | missed | fired}` (stalled with pc and ipsr).
- A release puts the saved PC back in a synced state when the core is at the loop (an interrupt that preempted it
  has returned); while it is not, again every 10 us. Each step (armed, mode seen, stalled, release due, each
  attempt, released) writes a line "agent: cpu.stall: ..." to the emulator's log.
- Refusals: "cpu.stall not offered in this test: ..." (carried_out false); "give one of at_us, in_us or on_hp";
  "delay_us: only with on_hp"; "delay_us must be an integer 0 to 9999"; "mode must be thread or handler";
  "exception: an exception number 2 to 178, needed with mode handler"; "exception: only with mode handler"; "within_us
  must be an integer 0 to 60000000"; "give at most one of release_on, release_at_us or for_us"; "release_after_us:
  only with release_on"; "release_on: only \"pb14_low\""; "release_after_us must be an integer 0 to 9000"; "on_hp
  must be an integer 1 or more"; "release must be true and alone"; "read must be true and alone"; "unknown argument:
  ..."; "clear must be true and alone".
- Limits: the loop is the emulator's stub, so an exception frame stacked while the thread (or the held handler) is at
  the loop names the stub as its return address; the registers other than PC keep what the image had at S; WFI and
  WFE in the held code are never reached while stalled, so the core never sleeps then; the 1 ms sample while stalled
  is the only extra event. Runner self-check T-EMU-90 and T-EMU-91 (tests/baseline/cpu_stall_check.py, m1_smoke
  [2zz2]); on_hp and release_on pb14_low are not covered there (net_test has no 1027 socket and cannot drive the PA DAC reset line
  while its thread is held).
- The duty form (2026-12-28, the coordinator's go for gate's item 8: a keyed run under a DRDY storm at the DL1 floor):
  `{mode: "handler", exception: N, duty_us: D, period_us: P}` with one of `at_us`, `in_us` or `on_hp` (with
  `delay_us` 0 to 9999, as above) and at most one end, `for_us` (from S) or `release_at_us` (emulated us since boot);
  no end: until `{release: true}` or an MCU reset. From S the time is cut in periods of P us
  ([S + kP, S + (k+1)P)); in each period the first entry into exception N's handler is held D us, then the handler
  runs on as entered. So the handler takes at least D/P of the time (e.g. exception 56, EXTI15_10, with D 840 and P
  1000: 84 % of each ms), and the thread gets what is left after the held handler, its own runs and every other
  interrupt. Interrupts of higher priority than N (the image's timers, as their priorities stand) preempt the hold
  as they would the handler. N's own edges and others of the same or lower priority wait; N's pendings merge as on
  the chip.
  - How: at S the handler's address is read from the vector table (VTOR + 4N) and a hook is set at its first
    instruction. The core's thread runs the hook, so the hold starts at the entry itself. At a held entry the PC goes to a stub in the
    emulator's stub memory that pushes r0 and r1, spins on a flag word in that memory, pops them and jumps
    to the handler's first instruction. The release timer writes the flag D us after the entry (a bus write, no PC
    write), so a hold ends on time even while a higher-priority interrupt runs. The registers, stack and NVIC are the
    image's; at the handler's start nothing it relies on has changed. The stub's 8 bytes sit below the stacked frame
    while held.
  - Arguments: `duty_us` 1 to period_us - 1; `period_us` 100 to 1000000; `mode` must be "handler" with `exception`
    2 to 178; `within_us`, `release_on` and `release_after_us` are the one-shot form's and are refused here.
  - Answer: `{state: armed, form: "duty", mode, exception, duty_us, period_us, at_us | on_hp + delay_us +
    armed_at_us, for_us | release_at_us (if given), stub}`.
  - Record: `{read: true}`'s `duty` field (null before any duty arm since power-on): `state` (armed, running, ended,
    missed, fired), `exception`, `duty_us`, `period_us`, `armed_at_us`, `at_us` or `on_hp`/`delay_us`/`hp_seen`,
    `end` (none, rat, for) and `end_arg_us`, `start_t_us` (S), `end_due_us`, `end_t_us`, `end_by` (for_us,
    release_at_us, release, reset), `handler` (the hooked address), `missed_reason`, `window_us` (S to the end, or to
    now), `periods`, `holds` (held entries), `holding`, `hold_us_min`, `hold_us_max`, `hold_us_mean`, `held_share`
    (the held time over the window), `entries_unheld` (entries in the window not held: the rest of each period),
    `sample_us` (50), `samples`, `samples_exception` and `samples_thread` (50 us samples in the window with IPSR N, and
    IPSR 0), `sampled_exception_share` (the time in the handler, held or not; a coarse cross-check, as the samples fall on the
    emulator's time steps: 0.8043 to 0.8185 against a held share of 0.84 in T-EMU-93, which allows 0.05), `stub`.
  - `{release: true}` while a duty runs ends it (end_by release), any hold in progress released; else it acts on the
    one-shot stall as above. `{clear: true}` drops a duty arm not yet started.
  - One duty at a time: a new duty arm while one runs is refused ("a duty stall runs: {release: true} first").
    After it ends, a new duty arm works in the same boot. An MCU reset ends a running duty (fired, the hook removed)
    and turns an armed one into missed; a power-on drops it. The duty form and the one-shot form are separate (their
    own stub, record and timers); do not run both on the same handler at once.
  - A start finds no handler in the main flash (VTOR not set, or the entry elsewhere): missed, with missed_reason.
  - hw.trace: `{kind: "stall", result: "duty_start", exception, handler, duty_us, period_us}`, `{kind: "stall",
    result: "duty_end", by, holds}`, `{kind: "stall", result: "fired", form: "duty", holds}` and `{kind: "stall",
    result: "missed", form: "duty"}`.
  - Refusals (besides those above that apply): "the duty form needs both duty_us and period_us"; "the duty form
    needs mode \"handler\" with an exception"; "period_us must be an integer 100 to 1000000"; "duty_us must be an
    integer 1 to period_us - 1"; "give at most one of release_at_us or for_us"; "unknown argument with duty_us: ...".
  - Cost: one hook hit per entry of exception N while it runs (an entry not held returns at once), one timer event
    per hold and one 50 us sample; the emulation runs slower in the window. Not for a counted timing row unless
    the row is the duty run itself.
  - Limits: the hold is the emulator's stub, not the image's code, so an exception frame stacked by a preempting
    interrupt names the stub; the first held entry of a period is the first entry the hook sees in it (an entry
    whose start falls in the period); a period whose first entry comes late has a shorter share; D past the
    period's end delays the next period's hold to the next entry after the release. Runner self-check T-EMU-93
    (tests/baseline/cpu_stall_check.py, m1_smoke [2zz2]): net_test's EXTI15_10 at 48 kHz held 840 of each 1000 us
    for 300 ms, an echo during and after, fired at reset.wdt, refusals; on_hp is not covered there.

## `cpu.timebase`

(2026-12-30, for tb's T-A3-83 through the coordinator; the form proposed, tb's provisional name kept. Offered only on
the model whose timer and CYCCNT reads are at the core's own time: endpoint `emulator.core_time_reads: true`; not
offered with `G7250_TIM_SYNCED_CNT=1`.)

- What it does: from an emulated time the DWT cycle counter (CYCCNT) holds its count and DWT_CTRL's CYCCNTENA reads 0,
  whatever the image writes to DWT_CTRL. The image's own CYCCNTENA bit is kept: at the clear the counter counts again
  from the held count if the bit is set. A CYCCNT write while stopped sets the held count. The stop takes effect at
  the image's first DWT access at or after the time, with the count of that time.
- Arguments: `{action: "stop", at_us | in_us, keep_over_reset?}`: `at_us` emulated us since boot (a time already past
  stops at once), or `in_us` from now; `keep_over_reset` (default false): the stop (or an arm not yet reached) stays
  over an MCU reset (the image's RESTART, a software reset, a watchdog reset); false: an MCU reset drops it. A
  power-on (power.cycle, the restart after power.cut) drops it always.
- `{action: "clear"}`, or `{clear: true}` (fixture_options "clear"): ends a stop or an arm. `{action: "read"}`: the
  record.
- Answer: stop: `{armed: true, at_us, keep_over_reset}`; clear: `{cleared, state_before}` (none, armed, stopped);
  read: `{state: none | armed | stopped, at_us, keep_over_reset, stopped_at_us, cyccnt, cyccntena_written}`.
- Refusals: "action must be stop, clear or read"; "give one of at_us (emulated us since boot) or in_us (from now)";
  "at_us must be a non-negative integer" (or in_us); "keep_over_reset must be true or false"; "unknown argument:
  ..."; "action clear takes no other argument" (or read); "the time base is stopped: {action: \"clear\"} first" (a
  stop while one holds); with `G7250_TIM_SYNCED_CNT=1`: "cpu.timebase not offered ...".
- Limits: only CYCCNT; the timers (TIM2 to TIM7, TIM12 to TIM14) and SysTick run on. No interrupt is raised.

## `adc.stall`

(2026-12-30, gate through the coordinator, for fw-m4's finding on the image's ADC wait; for a tb row: RF off within
Table A3-2's bound with the fault named, the next key refused, recovery only after a reset.)

- What it does: one sensor conversion never ends. At the first conversion of the chosen signal at or after the start
  (and, with `keyed`, only one made while RF is on), the converter holds it: the conversion stays started, its
  end-of-conversion and end-of-sequence flags are never set, the result keeps its old value, and no interrupt or
  transfer request comes. The image's own stop or disable of the converter ends a held conversion as on the chip (no
  result). After that a `sticky` arm holds the next conversion of that signal again; a once arm is spent.
- Arguments: `{signal?, keyed?, at_us | in_us, sticky?, keep_over_reset?}`: `signal` one of supply, forward, reverse, pa_current, pa_temp
  (sensor.raw's names), or any (the default: the next conversion of any signal); `keyed` (default false): only a
  conversion made while RF is on (key.log's key 1 with the bias on) is held; `at_us` emulated us since boot or `in_us`
  from now (default now; a time already past arms at once); `sticky` (default false); `keep_over_reset` (default
  false): the arm stays over an MCU reset (the image's RESTART, a software or watchdog reset), so the first matching
  conversion after the boot is held; a hold in progress ends at the reset (the converter resets: end_by reset). A
  power-on drops the arm always.
- `{clear: true}` (fixture_options "clear"): ends a hold at once (the held conversion then completes as usual) and
  drops the arm. `{read: true}`: the record.
- Answer: arm: `{state: "armed", signal, keyed, at_us, sticky, keep_over_reset, armed_at_us}`; clear: `{cleared, state_before}` (none,
  armed, held); read: `{state: none | armed | held | ended, signal, keyed, at_us, sticky, keep_over_reset, armed_at_us, held_signal,
  held_at_us, ended_at_us, end_by: null | stop | disable | clear | reset, holds, adstart}`. `holds` counts the held
  conversions since the arm; `adstart` is the converter's start bit now (1 while held).
- Refusals: "unknown argument: ..."; "signal must be one of ... or any"; "keyed, sticky and keep_over_reset must be true or false";
  "give at most one of at_us or in_us"; "at_us must be a non-negative integer" (or in_us); "read must be true and
  alone"; "a conversion is held: {clear: true} first" (an arm while one is held).
- Limits: only the main sensor converter; the second converter and the internal channels are not held. An MCU reset
  ends a hold (end_by reset) and drops the arm unless keep_over_reset; a power-on drops both. A hw.trace event `{kind: "adc_stall", channel, rank,
  sticky}` marks the hold while hw.trace runs.
  Runner self-check T-EMU-94 (tests/baseline/cpu_stall_check.py, m1_smoke [2zz2]): net_test's conversion held until
  the image's stop, once and sticky, keyed off while RF is off, clear, dropped at reset.wdt, refusals; keyed while RF
  is on is not covered there (net_test has no RF).

## `hw.pcgap`

(2026-12-30, gate and tb through the coordinator: tb's T-A3-82 (f) tick-gap point, judged on the emulator, where a
counted row cannot use the runner's diagnostic code hooks.)

- What it does: one code hook at the given address. From the start to the end each execution of that address is a
  hit at its emulated time (whole us); the record keeps the hit count, the first and last hit, the longest gap
  between two consecutive hits and its start, and how many gaps were over 2, 5 and 19 ms. With `keyed`, only a gap
  whose two hits both came while RF was on (key.log's key 1, the bias on, the drive nonzero) counts.
- Arguments: `{address, from_us | in_us, for_us | until_us, keyed?}`: `address` the code address as a hex string or an
  integer, from the image's own ELF (its symbol's value; the Thumb bit is dropped), in the main flash or the AXI SRAM;
  `from_us` emulated us since boot or `in_us` from now (default now); `for_us` from the start or `until_us` (default
  none: until a clear); `keyed` (default false).
- `{clear: true}` (fixture_options "clear"): ends it and removes the hook. `{read: true}`: the record.
- Answer: arm: `{state: "armed", address, from_us, until_us, keyed}`; clear: `{cleared, state_before}` (none, armed,
  running); read: `{state: none | armed | running | ended | cleared, address, from_us, until_us, keyed, count,
  first_us, last_us, longest_gap_us, longest_from_us, longest_keyed, gaps_over_us: {2000, 5000, 19000}}`.
- Refusals: "unknown argument: ..."; "address must be a code address in the main flash or AXI SRAM ..."; "keyed must
  be true or false"; "give at most one of from_us or in_us, and of for_us or until_us"; "... must be a non-negative
  integer"; "the end must come after the start"; "a gap measure runs: {clear: true} first"; "that address is the boot
  hook's"; "read must be true and alone".
- Limits: one address at a time. The hook stays over an MCU reset: a gap across a reset counts like any other. A
  power-on removes it. The measure ends at the first hit after `until_us` or at the first read once the emulated time
  is past it, whichever comes first (2026-12-31: before, only a hit ended it, so with no hit after the end, for example
  the image reset or its edges stopped, the read said running for ever); the hits up to `until_us` count, and the time
  from the last hit to `until_us` is no gap. A code hook ends the emulator's translation block at its address at every hit and runs a host
  callback there: no emulated time, but host time per hit and a time resync at the hook. On the model whose timer
  reads are at the core's own time (endpoint `emulator.core_time_reads: true`) that resync no longer changes what a
  nearby timer read returns. List an address that runs at most every few hundred us (a tick's entry), not a hot loop:
  a hot address slows the row by orders of magnitude. Not with the runner's diagnostic code hooks at the same
  address (one removes the other).
  Runner self-check T-EMU-95 (tests/baseline/cpu_stall_check.py, m1_smoke [2zz2]): net_test's EXTI15_10 handler at the
  DRDY rate (about 4800 hits in 100 ms, the longest gap near 21 us), one 5 ms cpu.stall hold (one gap of 5 to 7 ms),
  keyed with RF off (no gap counted), clear, refusals; keyed while RF is on is not covered there.

## `sensor.raw`

- Arguments: `signal` supply, forward, reverse, pa_current or pa_temp; `value` (integer >= 0, the raw conversion
  result); no other argument; or `{clear: true}` (every signal back to its modelled voltage).
- Answer: `{}`.
- Refusals: "emulator not ready"; "clear must be true and alone"; "unknown signal <s>: one of ..."; "value must be an
  integer >= 0 (the raw conversion result)"; "unknown arguments [...]".
- Options: `clear`.
- Limits: Limit: given as is, no scaling to the image's resolution and no clamp; holds until set again, cleared, a
  power cycle or the restart after a power cut. An MCU reset (the image's own reset or RESTART, a watchdog reset,
  reset.wdt) keeps it, as a sensor's voltage does not change at an MCU reset (2026-12-28, tb's T-B8-13; before, any
  reset cleared it).

## `fpga.frame`

- Arguments: none.
- Answer: `{frame, writes}`: the last configuration frame (command 0x01) as lower-case hex, null before any, and the
  number of such commands since boot.
- Refusals: "emulator not ready"; "fpga.frame takes no arguments".
- Limits: Limit: a power cycle clears both; name and shape proposed, not yet agreed.

## `fpga.rx`

- Arguments: `tone_hz` (number >= 0) and `level` (0 to 1 of full scale), no other argument; or `{clear: true}`.
- Answer: `{}`.
- Refusals: "emulator not ready"; "clear must be true and alone"; "tone_hz (a number >= 0) and level (0 to 1 of full
  scale) needed"; "unknown arguments [...]".
- Options: `clear` (back to the platform's tone, 1000 Hz at 0.01).
- Limits: Limit: a complex tone from the next sample on; it outlives a power cycle; name and shape proposed.

## `supply.sim`

- Arguments: `result` "mismatch", "timeout" or null, alone.
- Answer: `{}`.
- Refusals: 'result must be "mismatch", "timeout" or null, and alone'.
- Limits: Limit: from the next power-on until null: "mismatch" locks another valid supply configuration than the one
  the image writes first; "timeout" lets the write take but the supply never reports ready. Each test's result lists
  `emulator.supply_at_power_on`.

## `sensor.set`

- Arguments: `name` supply_mv, fwd_power_mw, rev_power_mw, current_ma or pa_temp_mc; `raw` (integer >= 0);
  `while_keyed` (bool, default false); `follow_drive` (bool, default true; false only with while_keyed true); or
  `{name, clear: true}`.
- Answer: `{}`.
- Refusals: "emulator not ready"; "unknown name <n>: one of ..."; "clear must be true, with the name only"; "not in
  HIS: <name> (no conversion constants; give raw)" (a value without raw); "raw must be an integer >= 0 (the
  conversion result)"; "arguments: name, raw, while_keyed (true or false), follow_drive (true or false)";
  "follow_drive must be true or false"; "follow_drive false needs while_keyed true".
- Options: `clear`, `raw` (the bench sends raw, converting with the endpoint's `sensor_conv`), `follow_drive`.
- Limits: Not delivered: engineering units and `sensor_conv` (no calibration set has one yet, so the bench skips
  those tests). Limit: with while_keyed the value reads only while RF is on, else 0. RF on (2026-12-15): key.log's
  key is 1, a bias output is above 0, the drive is above 0 (RF commanded), and the image has not read the RF-off word
  since the key was latched; back to 0 at the first of key 0, bias 0, drive 0 or an RF-off word read (before, the key
  with a bias was enough: a forward reading at a key latch before RF was driven made the image fault, ek35 T-A3-13).
  `follow_drive: false` (2026-12-15, the coordinator for T-A3-73: a fault case, power that does not follow the drive):
  the value reads while RF is held: key.log's key is 1, a bias output is above 0 and no RF-off word read since the
  key latch, whatever the drive (a REDUCE that lowers the drive to 0 leaves the reading at the set level); back to 0
  at the first of key 0, bias 0 or an RF-off word read, so it never reads while not keyed. A keyer-fed key
  (2026-12-29, the coordinator for fw-m4's T-A3-11 break-in case: in the hang delay after an element's end the key,
  the bias and the drive stayed up with no element, so forward power read with no RF and the image raised
  RF_NOT_KEYED): once the image has stored a CW element word (cw.log's word, emu-keys builds) since the key latched
  (chain A's key bit rising), RF on and RF held also need the last stored mark to be 1, inside an element; an end
  store (mark 0) ends the reading at once, the next start store brings it back (with the other conditions). A key
  with no element word stored (PTT and DUC I&Q keys, and every build but emu-keys) keeps the rule above. Honest
  limit: the mark is the image's own record of its keyer. The emulator has no FPGA keyer or TX-enable model and no
  independent RF detector, so the reading follows what the image says it keys; a fault in the keyer itself (RF on
  where the image records no element) is not shown. Terms (gate, 2026-12-29), for a keyer-fed key: the PA DAC's
  drive word is "drive" (it may stay above 0 between elements and in the hang delay), and the element word's mark 0
  is "RF off" (the element's end, the image's keyer record); a drive word of 0 is the drive's end, not RF off.
  Self-check: cw_log_check.py (m1_smoke [2zza]). Like sensor.raw's words
  (2026-12-28): kept over an MCU reset (the image's reset or RESTART, a watchdog reset, reset.wdt), cleared by
  `{name, clear: true}`, a power cycle or the restart after a power cut.

## `store.map`

- Arguments: none.
- Answer: `{file, sha256, text}`: the build's store map as fw wrote it, from the image folder.
- Refusals: "store.map takes no arguments"; "no store map in the image folder"; "the store map <f> listed in
  SHA256SUMS is missing"; "the store map <f> does not match its SHA256SUMS entry" (all carried_out false).
- Limits: Limit: the emulator does not interpret the text.

## `vendor.install`

- Arguments: none (format section 4, the reference model's shape).
- Answer: `{}`.
- Refusals: "vendor.install takes no arguments"; "emulator not ready".
- Limits: Limit: a power cycle whose new emulator loads the image as at the run's first start (erased flash, the
  ELF, any --flash-preload), so no secret is stored and a new first-secret window opens; the old flash's contents and
  ECC marks are gone, the fixtures' other state (forced inputs, ch394.silent, DHCP) stays as at a power cycle. What
  the vendor path writes on a real radio beyond that is not modelled. T-EMU-69.

## `ch394.mac`

- Arguments: `mac` (12 hex digits, alone; any value, all zeros, all ones and group addresses included), the format's
  shape (0117).
- Answer: `{}`.
- Refusals: "mac: 12 hex digits, alone"; "emulator not ready"; the emulator's own text.
- Limits: Limit: the chip's own MAC, which SHAR takes at the chip's next reset (RST#, its soft reset, a power-on),
  kept across power cycles for the test's emulator; the running SHAR is not changed. The endpoint's radio.mac stays
  the runner's built-in MAC (what the image then uses is for the bench to judge). T-EMU-70.

## `icmp.unreach`

- Arguments: `port` (0..65535), `ip` (a.b.c.d; default hosts[0]'s address, the bench's first host), the format's
  shape (B11.10).
- Answer: `{}`.
- Refusals: "port 0..65535, ip a.b.c.d (default hosts[0])"; "emulator not ready"; the emulator's own text.
- Limits: Limit: the CH394 model sets UIPR (0x0028..0x002B) to the address, UPORTR (0x002C..0x002D) to the port and
  IR bit 6 (UNREACH) now, raising INT# where IMR enables it; no datagram is involved. The addresses and the bit are the
  W5500 register map, which the CH394 follows (his/40); CH394DS1 V1.2 §7.1.7 (GINT UNREACH, UNIP, UNPORT) not yet
  checked against them. T-EMU-71.

## `rf.log`

- Arguments: `action` "start", "read" or "stop"; `from` (integer >= 0, default 0).
- Answer: start `{t_us, relay_word_base}` (the latched relay word at the start, null before the first latch of this
  emulator start); read and stop `{t_us, count, dropped, from, next, events}`, each event `{t_us, kind, value}` at the
  moment the image commands the change (the port write or the latch edge), on hw.trace's clock; at most 5000
  events a page, 100000 kept. A start clears the list and takes the present state as its base (no event for it).
- Kinds (tb's first tier, 2026-12-06): `key` 1, 0 (as key.log: chain A's latched bit 7 with its output enable low);
  `tr_lines` 0..15, the four T/R lines as a mask, one bit per line in the order of the cleared HIS's keying
  sequence (HIS 85 "Keying", PROBABLE), a bit set while its line is at its transmit level, at each change; `tr` 1
  when all four are at their transmit levels, 0 when all four are at their receive levels (a mixed state keeps the
  last value); `rf` 1 while key is 1 and the PA drive word is non-zero, 0 when either ends; `relay_word` 0..127
  (2026-12-08), chain A's latched bits 0-6 (the TX low-pass bank) as the raw word, no band mapping, at each latch
  that changes them (the same word again or bit 7 alone gives none; the output enable not looked at). Several at
  one command: rf 0 first, then relay_word, key, tr_lines, tr, then rf 1. `standby` (2026-12-08): one event at each
  console line "p2: session of <ip:port> ended (Watchdog)" (the image's watchdog session end, B5.6), with a `peer`
  field (that ip:port); value the integer us since the last datagram from that ip:port to the C and C ports 1024 to
  1027 reached the radio, null when there is none since this emulator start.
- Refusals: "action must be start|read|stop, from an integer >= 0"; "emulator not ready".
- Limits: Limit: no kind `send`: the HIS does not say which T/R line is the rear SEND output (HYPOTHESIS); the bench
  takes it from `tr_lines` once the radio check names the line. `rf` is an emulator choice (no DUC output to watch:
  the FPGA bus stays closed; HIS 85 "the drive goes first"). A change the bench makes (dac.force, gpio.force) shows at
  the image's next command. `standby`'s age is the emulator's arrival time (a datagram written into an open
  socket's receive buffer; one the chip drops does not count), not the image's own receive clock, resolution 1 us;
  the image does not feed its watchdog with a C and C packet it discards (too short, B11.3; a stale High Priority
  packet in numbered mode, B11.6a), the emulator counts those too, so the age can come out shorter than the image's.
  The stamp is the line's first character, up to about 1 ms after the image's moment; the event is added at the
  line's end, so it can follow events with a later t_us. Not yet: keyed_timeout and ptt_edge (once an armed image
  runs); rx_att. A power cycle ends the log. T-EMU-73, T-EMU-76, T-EMU-77.

## `ram.cut`

- Arguments: `from`, `to` (a range [from, to) in RAM, integers or hex strings, from < to, at most 4096 bytes);
  `after_writes` (integer >= 1, default 1); `drop` (bool, default false); `reset` ("watchdog", the default, or
  "software"); or `{read: true}`; or `{clear: true}`.
- Answer: arm `{from, to, after_writes, drop, reset, state: "armed", armed_at_us}`; read `{state (none, armed or
  fired), from, to, after_writes, drop, reset, writes_seen, fired_at_us, resets_kept, last_write {address, size,
  value, pc, made}, stores}` (last_write null before the first write; stores: the image's stores into the range since
  the arm, in order, at most 64, each `{n, pc, address, size, t_us}`, n counted as after_writes counts, an STRD one
  entry of size 8); clear `{cleared, state_before}`.
- Refusals: "from and to: an address range in kept RAM, from < to (at most 4096 bytes)"; "after_writes must be a
  positive integer"; "drop must be true or false"; "reset must be watchdog or software"; "clear must be true and
  alone"; "emulator not ready".
- Options: `clear` (ends an armed cut; nothing armed is no error).
- Limits: Limit: tb's shape (2026-12-08, T-A3-62). The cut is an MCU reset that keeps RAM: the watchdog's (as
  reset.wdt; the image reads the watchdog as its reset cause), or with reset "software" the one a commanded software
  reset gives (the image reads software as its cause), at the after_writes-th image store into the range. drop false: the reset comes after
  that store has reached the kept RAM (its instruction has completed; the emulator has no cache or write buffer in
  front of RAM, so a made store is in RAM). drop true: it never reaches it (the emulator reads the range when its
  write watch sees the store, lets the store complete, puts the range back before any other instruction runs and
  halts the core there). The core is halted from the cut until the reset. fired_at_us is on hw.trace's clock; a
  hw.trace event `{kind: "ram_cut", address, size, made}`. One store instruction is one write (an STRD once, two
  STRs twice). The cut falls between the image's stores: one store is never torn inside itself. Writes by DMA are not
  counted. ECC errors of kept RAM stay not modelled. An arm not fired is kept over MCU resets (resets_kept counts
  them) and watched again from each boot; a power cycle ends it (RAM is lost there anyway). The bench clears every
  arm it set at each case's end. T-EMU-79.

## `rx.signal`

- Arguments: `kind` "counter" or "off", alone.
- Answer: `{kind, state ("on" or "off"), n_next_block}` (n_next_block: the n the next DRDY block starts at).
- Refusals: "kind must be counter or off, and alone"; "emulator not ready".
- Limits: Limit: tb's shape (2026-12-08, T-B11-17, spec 4211d99). counter: DDC0 sample n carries I = n mod 2^24 and
  Q = 2^24 - 1 - I in the two 24-bit values of the RX read, in place of the tone. n is counted at the base rate of 384
  kS/s, the highest DDC0 rate: it advances by 8 at every DRDY edge whatever the rate, and the block of that edge
  holds 8, 4, 2 or 1 samples at rate index 0 to 3 with n = 8b, 8b + step, ..., the step 1, 2, 4 or 8 (so the step
  per sample shows the rate). A block the image does not read shows as a gap of 8 in n; a rate change takes effect
  from the next block; n runs on across retunes and rate changes, and over an MCU reset (the FPGA keeps running); it
  starts at 0 at power-on and wraps at 2^24 (about 43.7 s at the base rate). n is the model's index on its DRDY
  grid (about 48 kHz of emulated time), not the radio's ADC clock; a sample read beyond its block's count runs on
  with the same step. off: the tone again (the platform's, or fpga.rx's). The setting outlives a power cycle (n
  from 0 again); it ends with the test's emulator. T-EMU-82.

## `pa_dac.fail`

- Arguments: `when` "key" or "next", `channel` 1..8 (default 1, the PA drive); or `read` true alone; or `clear`
  true alone.
- Answer: an arm `{when, channel, state: "armed", armed_at_us}`; a read `{state ("armed", "fired" or "cleared"),
  when (null once fired or cleared), channel, armed_at_us, fired_at_us, write, latch_pulsed, modf}`, `write`
  `{channel, value, raw, t_us}` of the failed word (null before a firing), `latch_pulsed` true when the image still
  pulsed the latch line for the failed word (null unless fired), `modf` whether SPI2's status shows the mode fault
  now; a clear `{cleared, state_before}`.
- Refusals: "when must be key or next (and channel 1..8), no other argument"; "channel must be an integer 1..8";
  "read must be true and alone"; "clear must be true and alone"; "the supply is cut"; "emulator not ready".
- Limits: Limit: tb's shape (2026-12-08, T-A3-79, spec 05dcf2b) with the emulator's three changes, agreed by tb and
  fw-m3 (their driver sends a word as two bytes and checks the status error flags before each byte, not in its end
  wait). The emulator learns a word's channel only from its first byte, so the arm fires there: from the image's
  next SPI2 status read on the status shows MODF, and no later byte reaches the DAC until MODF ends (the image writes
  the flag's clear bit, turns SPI2 off, or the MCU resets): a driver that checks before each byte stops before
  byte 2, its write returns the error and it does not pulse the latch. The word is never latched, even if the latch
  line pulses (`latch_pulsed`, a bench note). `value` is null when only the first byte went in (the usual case),
  `raw` that byte as hex (as hw.trace pa_dac raw). when "key": the first word for the channel after the next key 1
  (key.log's key: chain A's latched bit 7 with its output enable); a word already under way at the key does not
  count. when "next": the channel's next word, whatever causes it. One firing per arm; a new arm replaces an unfired
  one. An unfired arm is kept over an MCU reset (the key wait starts again); a power cycle ends it (read: cleared).
  Each arm, firing, latch pulse and clear is in the emulator log; hw.trace has `{kind: "pa_dac_fail", channel,
  value, raw}` at the failed byte. T-EMU-84.

## `rx.overrun`

- Arguments: `ms` (integer 1..60000, radio time).
- Answer: `{}`.
- Refusals: "ms must be an integer 1..60000, no other argument"; "no DDC0 socket open"; "emulator not ready".
- Limits: Limit: tb's shape (2026-12-10, T-B11-05, T-B11-18), worded as the emulator does it. For `ms` of radio
  time from the call, the network chip shows the DDC0 socket (the open UDP socket whose source port is 1035) with no
  free transmit space, and a send on that socket in the window sends nothing: net.log has one entry "dropped" with
  reason "tx buffer full (rx.overrun)" and "signalled": "TIMEOUT", and the send ends with the socket's timeout
  interrupt flag, not its send-done flag (since 2026-12-27: a send whose space check came before the window opened is
  reported lost, not done). The timeout flag is this test method's chosen refusal signal, not the chip's behaviour:
  the chip's documentation gives that flag for an address-resolution time-out and says nothing on what a full window
  signals; the method only makes the loss visible to the image. After `ms` the true free space shows again. That whole DDC0 packets are lost is
  the image's reaction (it skips a packet when no space shows, or sends and loses it); the emulator gives the chip's
  state only. No DDC0 socket at the call: refused. hw.trace has `{kind: "rx_overrun", ms, socket}` at the start. The
  image opens its port-1035 socket at start, so the arm is taken even while DDC0 does not stream (before P-RX-2); then
  nothing is sent and nothing is lost.

## `rx.late`

- Arguments: `count` (integer 1..100) and `delay_us` (integer 1..1000000); or `read` true alone; or `clear` true
  alone.
- Answer: an arm `{}`; a read `{armed, fired}` (armed: late services left; fired: those done); a clear `{cleared,
  state_before}`.
- Refusals: "count must be an integer 1..100 and delay_us 1..1000000, no other argument"; "rx.late is armed already
  (clear it first)"; "read must be true and alone"; "clear must be true and alone"; "emulator not ready".
- Limits: Limit: tb's shape (2026-12-10, T-B11-18; B11.7, HIS 80 F4-Q6), worded as the emulator does it: the
  emulator cannot delay the image's own service, only what it services, the FPGA's sample-ready edges. Each of the
  next `count` late services is a gap: for `delay_us` no sample-ready edge reaches the processor while the FPGA's
  sample blocks run on (their samples are lost), then one edge, the late one; at least one normal period follows
  before the next gap. A gap ends at the first sample-ready tick at or after its end (whole periods). After a late edge
  the image reads the newest block: the emulator's choice (HYPOTHESIS), since HIS 80 F4-Q6 says the real behaviour is
  not known; with rx.signal's counter the gap shows in the sample index. One arm at a time; kept over an MCU reset
  (the FPGA side); a power cycle or a clear ends it. hw.trace has `{kind: "rx_late", delay_us}` at each gap's start.
  As rx.overrun, it shows only once DDC0 runs.

## `rf_off.fail`

- Arguments: `when` "key" or "next"; or `read` true alone; or `clear` true alone.
- Answer: an arm `{}`; a read `{state ("armed", "fired" or "cleared"), attempts, first_t_us, taken_t_us}`; a clear
  `{cleared, state_before}`.
- Refusals: "when must be key or next, no other argument"; "read must be true and alone"; "clear must be true and
  alone"; "the supply is cut"; "emulator not ready".
- Limits: Limit: T-A3-80 with fw-m3's 0129 build (the coordinator's and fw-m3's shape, 2026-12-10): in that build the
  FPGA RF off is a no-op that reads the RF off word (docs/PRODUCT-RUNNER.md, "Emulator identity"): 0 means the RF off
  took, non-zero that it did not. when "next": from the next read of the word; when "key": from the first read after
  the next key 1 (key.log's key). From then on every read returns 1 until a clear; then 0 again. `attempts` counts the
  reads that returned 1, `first_t_us` is the emulated time of the first (null before). `taken_t_us` (tb, 2026-12-10):
  after a clear of a fired arm, the emulated time of the first read of the word (which returns 0: the retry that took);
  null until then, and null if the arm never fired; a new arm resets both. A fired or unfired arm is kept
  over an MCU reset; a power cycle ends it (read: cleared). hw.trace has `{kind: "rf_off_fail"}` at the first failing
  read. Images other than that build never read the word, so the arm never fires there.

## `log.corrupt`

- Arguments: `seq` (integer >= 0, an entry number of the kept log ring).
- Answer: `{seq}`.
- Refusals: "seq must be a non-negative integer"; "entry <n> is not in the ring"; "emulator not ready"; the
  emulator's own text.
- Limits: Limit: offered only with `G7250_LOG_RING` (not in the endpoint); one bit of the entry's first text word
  flips at the next MCU reset, once; a power cycle drops it; a change of the firmware's log layout makes it wrong.

## Diagnostics: `insn.count` (only with G7250_INSN_LOG, never offered in a counted run)

- Diagnostics only (2026-12-06): offered only when the runner runs with `G7250_INSN_LOG` set, so never in a counted
  run. Not part of the bench interface.
- Arguments: none.
- Answer: `{t_us, instructions}`: emulated time (on the agent's time base) and the guest's executed instructions.
- Refusals: "fixture not offered: insn.count"; "insn.count takes no arguments"; "emulator not ready".
- Limits: Limit: with `G7250_INSN_LOG` the agent also appends `<unix ms> <emulated us> <instructions>` to that file
  every 250 ms of host time (raw emulated time, a `# boot` line per emulator start); reads only. T-EMU-68.

## Not modelled in every run

Every result.json carries these run notes (testlist_run.py `BUS_FAULT_NOTE`, `CH394_ARP_NOTE`):

- The bus fault of a double ECC read, in flash and in retained RAM. In flash only the error flags are set and the data
  reads as stored, unless the bench marks the word with `flash.ecc` `bus_fault`, which also gives a BusFault (or a
  HardFault while bus faults are not enabled) without the fault address. In retained RAM an ECC error is not
  modelled at all. A pass does not show that an image survives the fault, and a run shows nothing about the branch
  for an unreadable retained word.
- The network chip's own ARP in UDP mode: a send delivers at once, with no ARP request on the link, the destination
  hardware address not filled and no send timeout; the send-with-given-MAC command acts as a plain send and forced
  ARP has no effect.
- The emulator's own stub memory for `cpu.fault` is mapped only in a boot whose test needs cpu.fault; in other tests
  cpu.fault is not offered and an arming call is not carried out.
