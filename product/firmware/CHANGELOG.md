# Changelog of the G7250 main firmware

The firmware's own record of what changed, toward r1.0. The owner's view is spec's release notes
(`analysis/release-notes-r1.0-draft.md` on `spec/draft`); this file follows them and names the
commits. Decisions are spec's `decisions/NNNN`; sections are those of
`spec/network-interface.md`.

## Unreleased: fw/v2 toward r1.0

Base: spec 1.0 (tag `spec-v1.0`, 2026-11-21, decisions 0001-0066), with the decisions accepted
after it, 0067-0115: 0084-0115 accepted by ON8ST on 2026-12-05 (spec/draft bc0335a), in fw/v2
from fw-m2's merge 3ec96ce. TX stays locked in every product image (`NOT_CALIBRATED`; 0036; the
build holds no board value yet, 0094 (b)), and the FPGA bus gate stays closed ([HIS] HIS 80). The
run-time TX path of 0115 (a) is M4 (`docs/m4-plan.md`).

### Receive and streams (M1)

- The DDC0 stream engine, its tuning from the High Priority packet, and the frame write behind
  the bus permit (B6.1, B6.8; 605699e, 16a417b, 84a1d00). The DRDY reader fills a ring in DTCM
  of 2048 samples, two 2 ms tick gaps at 384 kS/s (B11.7; 7935e6d).
- Wideband ADC0: its parameters, STREAM_STATUS byte, record fields and frame (B6.10; a8cc768).
- STREAM_STATUS reasons in the order of Table B8-3: the microphone byte (B6.11; 57d73e0); the
  DUC0 byte with 13, 12 and 2 before 14 (798e264), then 3 (rate) and 4 (bits) after 2 and 14
  (B10.6; c6e9103).
- A takeover keeps the DDC0 settings, and no sample outlives a session end (A2.4, B5; a10d45f).
- An address change keeps the sequence counters for the same host (B2.7; bef3ac5).
- On a slow link a `CAP_REQUEST` is answered with LINK_STATUS and STREAM_STATUS too, under the run
  requests' limit, besides the record (B5.8; T-B5-12; 189be1f). Under 0110 the radio-wide
  stream reasons run 10, 8, 9, so on a slow link every stream byte reads 8 (9ba4a29, eb6e9d2).
- While the radio uses a link-local address any source is inside its own subnet (0111; 4804216,
  60b9897).
- DHCP: a renewal that times out at or after T2 rebinds at once (451219e).
- A P-RX-2 candidate set for the T-B6-28 route exists in a test build only, never in a product
  image (Annex P; 0060; 76b5a9f, 1fd8d74).

### Control, telemetry and status (M2)

- `GET_STATS` lists Table M-6 (48 names, 0130) and this firmware's own 13 (`mgmt::OWN_NAMES`), all
  in every reply, with at least 100 bytes of A1.4's 1400 free (a host test fails a new name that
  would take that room). New among them: `idle_pass_max_us`, the longest net-loop pass that goes
  on to the idle sleep, from its start to that sleep, the load line below included: how long a
  1027 packet arriving meanwhile waits for its read. Its main receive step handled nothing, but
  read_hp's 1027 handling counts in it too (conservative); passes that leave by `continue` before
  it (recover_chip, relink, a reconfiguration) are not measured (0054; layout check
  `the_load_line_prints_on_an_idle_pass_inside_its_measured_span_on_a_buffered_console_0054`). Moved to the console's load line (`net: load ...`, once at start and
  every 60 s; `mgmt::LoadReport`), no longer in `GET_STATS`: the 11 step maxima `step_tick_us`,
  `step_dhcp_us`, `step_hp_us`, `step_ddc_us`, `step_duc_us`, `step_duc_iq_us`, `step_reg_us`,
  `step_disc_us`, `step_mgmt_us`, `step_events_us`, `step_send_us`, and the 10 per-second loads
  `wake_net_ps`, `wake_txpath_ps`, `wake_wdog_ps`, `wake_console_ps`, `wake_main_ps`,
  `busy_net_us_ps`, `busy_txpath_usps`, `busy_wdog_us_ps`, `busy_cons_us_ps`, `busy_main_us_ps`.
  Up to d1b59d7d the reply had no room for 14 of them (`busy_cons_us_ps`, `busy_main_us_ps`,
  `console_dropped` and every step), left out silently. No name was renamed; g7250ctl shows
  `GET_STATS` names generically, so it needs no change (openg7250, 10 Dec).
  New own entry after `console_dropped`: `drdy_gap_max_us`, the longest time between two DRDY
  services of one run since power-on (ddc::DrdyWatch). Less the DRDY period, it is the most a
  service was held off, by masked interrupts, another interrupt, flash work or the service
  before it (openg7250's go, 11 Dec; emu-ddc0 trial on 92aea5a7). 0 while DDC0 never ran.
  New on the load line, after the per-second loads: the net loop's own figures of the last whole
  second, `passes_ps`, `checks_ps` (checks of 1027 and 1029), `ddc0_slots_ps`, `ddc0_sent_ps`,
  `tick_us_ps`, `mgmt_us_ps`, `duc_iq_us_ps` (emu's T-B10-55 run on 1c2f46b2: the step maxima
  could not say how often a DDC0 slot came; not in `GET_STATS`, which has no room left).
- DDC0 first (unkeyed beside a DUC stream, or keyed CW or tune carrier; B10.7 "DDC0 beside a DUC
  stream" item 2): the DDC0 slot follows every check of 1027 and 1029 that leaves a DDC0 packet
  waiting, wherever the check stands, no longer only the two after the pass's ticks; beside a DUC
  stream (unkeyed, while a DUC stream runs by 0143's rule, below) a slot sends up to four packets
  (`ddc::DDC0_PER_SLOT_BESIDE_DUC`), 1027 within 10 ms (B2.3 firmware note; spec 4358a9a0); else
  one, under the 2 ms bounds. emu's T-B10-55 run on 1c2f46b2: at 192 kS/s one packet per 4.3 ms
  went, the rest lost.
- When a DUC stream runs (B2.3 "Beside a DUC stream" items 1 and 2; 0143), for the DDC0 slot's
  cap of four: from the owner's first DUC I&Q packet that feeds the DUC (read whole or its header
  alone) to 25 ms after its last one (`ddc::DUC_STREAM_END_MS`, `ddc::DucStream`); a check that
  leaves 1029 unread while a DDC0 packet waits reads 1029's received size, and a datagram held
  there counts as an arrival of a running stream. Ended at once when the owner's I&Q stops feeding
  the DUC (B10.7 "DDC0 beside a DUC stream" item 3: record `tx` bit 1 or 4 clear, no session, an
  update, a DUC-specific refusal, keyed with the radio's own CW or the tune carrier) or the owner
  changes; then one packet per slot and the 2 ms bounds. Replaces the 100 ms of our own
  (`ddc::DUC_STREAM_HOLD_MS`, gone).
- Keyed beside a DUC stream at a DDC0 rate up to `ddc0_keyed_max`, a DDC0 slot of one packet may
  go ahead of port 1029 right after a 1029 read, but only while the DUC FIFO holds at least 5 ms
  of samples (`ddc::KEYED_SLOT_DUC_MARGIN_MS`, `P2::keyed_slot_ok`; B10.7 item 1, spec 0145 (c),
  96e2fd4a; T-B10-58); otherwise 1029 comes first and DDC0 waits, a loss meanwhile being an
  unintended one (byte 30 bit [0], `rx_lost`), not reason 15.
- Keyed beside a DUC stream, each DUC I&Q datagram's data now comes in from the CH394 by DMA
  while the datagram before it is handled, instead of the CPU waiting for the transfer (about
  0.7 ms a datagram at 192 ksps). The bytes on the bus and their order are unchanged; RX_RD and
  RECV come up to the handling's time later. The build feature `duc-read-blocking` (image
  `out/test/g7250-duc-blocking.elf`) reads and then handles each datagram, as before.
- The limits of Table A3-2 take a new reading at every safety tick (`telemetry::fresh`), no longer
  the reading of up to 10 ms before (`SENSOR_READ_MS`): from a threshold crossing to its action
  is now at most one tick period and the next limits step: 7458 us with every step at its slowest
  in the emulator under load, within A3.10's 10 ms with margin for the radio's slower steps
  (T-A3-81 (b) and (c); up to about 17 ms before). The safety tick is due from any check after
  2 ms (was 2.5 ms), so it runs a little more often. The TLM_*
  registers, the status packet's sensor words and SENSORS_RAW keep the published reading and its
  10 ms cadence (B9.4).
- SHA-256 (management authentication, the update's image check) is built in sha2's compact
  software form, the same digest from a rolled loop: 6.6 KB less flash in each application slot
  (slot A 236772 to 230116 bytes, 87.8 %). The image check of an update (about 256 KB, with no
  session running) takes longer; nothing on a stream or a bound path hashes. The host tests use the
  same backend, checked against the FIPS 180 and RFC 4231 known answers.
- With DDC0 first (no DUC stream, or unkeyed beside one), the DDC0 slot follows only a check of
  1027 that found it empty: if the last check handled High Priority packets, 1027 is checked once
  more, and if that check handles some too, the slot waits for the next check. The tick site's
  slot follows the same rule (`read_hp_drained` reports drained only then). Before, a check that
  handled two packets followed by a slot of about 1.1 ms held 1027 for over 2 ms (emu's F3 on
  9e0edb2e: `hp_gap_max_us` 2227 at 96 kS/s, 2838 at 192).
- The safety tick ends a running session on a down link before it sends anything
  (`P2::end_if_link_down` at the start of `P2::tick_key`, as `P2::cnc` already did; 0132; gate
  review 166 F1): after a CH394 reset it could run before the pass's tick and push the changed
  `STREAM_STATUS` to the owner of the ended link.
- The safety tick runs from any check of 1027 once 2.5 ms have passed since it last ran
  (`session::SAFETY_TICK_DUE_US`), besides the pass's own tick sites: `P2::tick_key` (the keyed
  timeout, the TX time, the hang delay, the relays), then `P2::tick_limits` (the DUC take, the
  limits of Table A3-2, the sensors), each with a check after it. The keyed timeout (B10.5) and
  every reaction of Table A3-2 now keep their times under any load (A3.10; T-A3-81). Before, they
  ran once a pass, and keyed beside a DUC stream at 192 a pass lasted 48 to 62 ms (emu's proving
  rerun on 9e0edb2e), so they could come up to about 60 ms late.
- A DUC I&Q datagram's power (`fwd_window::packet_power`, for the crest factor and the last
  non-zero sample) is taken in one pass per 48-sample segment, with no divide per sample and no
  byte scan: a sample is non-zero exactly when its power is. Same result, host-tested against the
  old form (emu's proving rerun on 9e0edb2e: 260 us of handling per datagram keyed at 192).
- A plain `udp_send` (the keyed status packet, the pushes, the management replies) reads the free
  room once and writes the destination only when it changes, as `udp_send_deferred` already does:
  three chip accesses fewer per datagram (emu's proving rerun on 9e0edb2e: 145 us per keyed
  status packet at its 1 ms period). A datagram larger than the free room is refused before
  anything is written.
- The DRDY service reads the FPGA bus straight into the sample ring (`ddc::Ring::push_with`),
  no longer through a scratch buffer and a copy (emu's DRDY diagnostic on 3e99a61f: memcpy about
  10 % of the CPU at 192 kS/s). A block that is late, skipped or finds the ring full is still read
  over the bus, into the scratch buffer, so the bus cycle is the same; losses count as before.
- A DUC I&Q datagram's time in two step maxima: `step_duc_iq_us` is now its SPI read alone, and
  `step_ducproc_us` its handling (the owner and gap checks, the packet's power, the FIFO push). The
  keyed status packet sent between a pass's entries gets its own maximum, `step_stkeyed_us`. The
  long-pass line shows each with its count (emu's prove run on 3e99a61f: keyed, 1.74 ms a datagram
  against one every 1.25 ms, with only about 0.73 ms of it SPI at 16 MHz).
- The tick is three stretches with a check of 1027 and 1029 between them (0054):
  - `P2::tick`, the session part: the session tick, the record part, the notices.
  - `P2::tick_key`: the keyed timeout, the TX time, the relays.
  - `P2::tick_limits`: the DUC's take, the silence check, the limits and sensors, the underrun,
    the TX state, the stream status and the keyed pause's drain, in emu ek26's order.
  The last two run after the tick's sends, each with its own step maximum on the load line
  (`step_tickkey_us`, `step_ticklim_us`). Before, the tick was one stretch of up to 1983 us, which
  held 1027 over the 2 ms bound with no DUC stream (emu's prove run on 3e99a61f: `hp_gap_max_us`
  2115 before the key, 3333 in F3 at 192).
- The keyed pause (`STREAM_STATUS` DDC0 reason 15; 0142 item 1) stops the DRDY reader at its
  first pass and starts it again at the first pass after it. The skip at the unkey counts the
  samples discarded and the samples of the time the reader was off, at the rate, at least one
  packet, with no byte 30 bit [0] and no `rx_lost` (B11.7). The tick starts the pause from the status. Before,
  only a DDC0 pass could start it, and keyed beside a DUC stream none came (emu's prove run on
  3e99a61f, T-B10-55 at 192): the reader ran on through the key and took about 47 % of the CPU,
  and the ring overflowed. After the unkey, 8 packets of samples from the key went out with the
  old numbers, then a loss of 1790 numbers (`rx_lost` +1820, byte 30 bit [0] in 11 status packets).
- The DDC0 slot's time (`step_slot_us`, the long-pass line's `slot`) now ends with its last
  packet's SPI DMA (`chip.complete()` in `P2::ddc0_slot`). Before, the wait for that DMA fell into
  the 1027 check after the slot and showed as untimed `other`, about 0.8 ms a packet (emu's prove
  run on 3e99a61f: about 15 ms of `other` in a 21 ms pass with 16 slots). It costs no throughput:
  the next access to the chip waits for the DMA anyway.
- The 1027 read gap in two figures, each against its bound (openg7250's (A); F3 on 1c2f46b2:
  `hp_gap_max_us` 2178 and 2450 beside a DUC stream, read against 2 ms): `hp_gap_max_us` keeps only
  stretches that end with no DUC stream (B2.3, 2 ms), and the new own `GET_STATS` entry
  `hp_gap_beside_us` (after `hp_gap_max_us`; 16 characters, A1.4) those that end beside one
  (0143's rule, `P2::duc_stream_running`; B2.3 "Beside a DUC stream", 10 ms), where a slot of four
  DDC0 packets makes a stretch of up to about 3.7 ms by design. Both also end the console's load
  line. `GET_STATS` now leaves 75 bytes of A1.4's 1400 free (`mgmt::STATS_ROOM_FREE`, was 100).
- The console finds long passes (emu's prove55 run on 1c2f46b2: `busy_pass_max_us` 53393 and
  `wdg_gap_max_ms` 339 in a keyed span, which the step maxima did not explain): two more step
  maxima on the load line, `step_slot_us` (the DDC0 slot, a frame write included) and
  `step_catchup_us` (one part of the record's catch-up), and a line `net: long pass <busy|tail|general>
  N us: <step>=<us>[x<count>] ... other=<us>` for each pass over 10 ms that is the longest so far
  (`mgmt::LongPass`), with the time of each step in that pass and the time no step covers. The
  load line's worst case is now 1116 bytes of the 2048-byte console ring.
- DDC0 `STREAM_STATUS` reason 16, "set-up waits for the safe state" (spec 0144, 16a19412; B6.1,
  Table B8-3 right after 15; T-B6-29): a new DDC0 rate or frequency, or the first set-up, while
  armed or keyed waits for the A3.6 safe state for its frame, as before, and now says so: reason
  16 from the packet that brings it (pushed on change) until the safe state lets its frame be
  written, running clear and no DDC0 packet meanwhile; only the newest held set-up takes effect.
  At the frame write the stream goes on at the new set-up, skipping at least one number, without
  byte 30 bit [0], `rx_lost` or `rx_late`. A rate that is not offered stays reason 3. Before, the
  byte kept reading running (emu's T-B10-55 run on 1c2f46b2: a change from 192 to 48 kS/s while
  armed stopped DDC0 for the rest of the session with 0x0f pushed). `stream::SETUP_WAITS`,
  `ddc::asked`, `Ddc0::waits_for_safe_state`, `P2::rf_safe`.
- A busy pass (one that handled a P2 datagram) goes on to the loop's tail once every 10 ms
  (`mgmt::BUSY_TAIL_MS`): the `GET_STATS` copy, the console's load line, a management request on
  7251, the chip's interrupt flags (IP conflict, port unreachable) and the link check. Before, a
  stream that kept every pass busy (DUC I&Q on 1029, DDC0 first) left all of them out for its whole
  length (emu's T-B10-55 run on 1c2f46b2: requests from 31.59 to 45.00 s never read, no load line
  from 27.41 s). `idle_pass_max_us` measures such a tail from its start; the busy part is in
  `busy_pass_max_us`.
- The tick's sends (the High Priority status packet, the register and telemetry pushes;
  `P2::tick_sends`) are a stretch of their own, with a check of 1027 and 1029 before and after,
  so the tick is no longer one stretch of up to 1.9 ms between two checks (emu's T-B10-55 run on
  1c2f46b2: `step_tick_us` 1913, near the 2 ms bound with no DUC stream). Two more step maxima on
  the load line: `step_ticksnd_us` (the tick's sends) and `step_mghandle_us` (a management
  request's handling alone, without its receive, effects and reply), to find where
  `step_mgmt_us` 3692 went.
- A DRDY service is late, and counted in `rx_late` and `rx_lost`, only when it comes after the
  next DRDY edge was due: it is judged against a grid of the edges (the lowest latency seen, the
  DRDY period measured over 1024 services), no longer against the service before it, which
  counted a latency spread of half a period as a loss. emu's emu-ddc0 trial on be54bf20 served
  every DRDY within 31 µs of its edge while the image counted 2114 late services at 192 kS/s
  and one per packet at 48 kS/s (ddc::DrdyWatch). A late service counts the grid's edges, never
  fewer than B11.7's estimate from the time (spec d0d7f63) or the time over the measured DRDY
  period, rounded up. After a reader start, and after a
  loss of 64 edges or more, the next 64 services (1.3 ms) find the grid without a block taken:
  skipped at a start; after a long loss lost too, and counted at the warm-up's last service by
  the span since the loss, never fewer than its edges or d0d7f63's estimate (fw-m2's reviews).

- The ADC1 metering inputs read into the High Priority status packet, which is built and tested
  per byte (B9.2, B9.3, Table B9-1; 3714097, 4b65ea1). The status rates of B9.4 (d6c40ad).
- The telemetry registers computed from the raw words through the pending P-SEN-1 laws (B9.5;
  Table B8-2; 4d4e8bf). Absent sensors have no register (8dd4095).
- The ATU, antenna and sensor placeholders of Annex P, with tests (P-ATU-1, P-ANT-1, P-SEN-1;
  4b9f291, 24c3dec).

### Safety (M3)

- The limit evaluator of Table A3-2, row by row: SWR, PA temperature, forward power, supply
  voltage, supply current, sensor plausibility, RF while not keyed (A3.3-A3.5, A3.9a item 6;
  1719e1f to c3e0286, 83fe785). It is wired into the key path and inert while the thresholds are
  pending (cb72c49). REDUCE lowers the drive while a bound is exceeded (b5b6c84, c0997ea). A key
  without a PEP estimate is refused (b940911).
- Stale and duplicated High Priority packets never make a false edge (B11.6a; 28f99e7). They
  count in drop_1027 and each resynchronisation is logged (8372cc7). Short C&C packets are
  discarded whole before the key path (B11.3; f527630). A discarded High Priority packet feeds no
  session watchdog (B5.6; 7a7a501).
- **B11.15:** C&C, DUC I&Q and register packets from outside the radio's own subnet are
  discarded before anything sees them, counted in drop_<port> and logged (B11.1; T-B11-12;
  2626c4f). Before this fix, the image took them from any source.
- The unexpected stop and the commanded-reset word (A3.6; 0075, 0078; adb8f45). The stop path is
  entered once per run; a second entry resets at once (65ea289). The boot stage shows the last
  entry kept (de0c2e0).
- **The T-A3-62 lockup:** the kept counters are read once at start and cached, so no FAULTMASK
  window runs in steady state; a fault raised inside one was a lockup until the watchdog (A3.5;
  0075 point 5; f458436).
- **The WATCHDOG start:** set-up packets count before a run bit that follows within 1 ms, so
  WATCHDOG_STATE is no longer 0 at such a start (B5.1a, B5.6; dc5ce8d). A stop and the next
  session's set-up in one pass: the stop acts first (B5.4; 0da1c08).
- The key path refuses a key while its own PA enable is clear, whatever the caller's context
  says (B10.10, A3.6a; 1ee43b4).
- The TX path check runs in the boot stage too, handed to the application within 100 ms (A3.6b;
  0066; cb65fef, 1936a20).
- The ADC1 metering inputs are LeaveUntouched rows of the safe state ([HIS] HIS 85; 305ed9a,
  948a613).
- The port-1027 rule of 0054: one datagram between two reads of 1027, 1027 read around a
  management request and during a DHCP renewal, a late record sent one part at a time, and the
  longest gap in GET_STATS `hp_gap_max_us` (B2.3; 0059; f4eef48, eddcd54, f3ae042, 5223767).

### The decisions accepted on 2026-12-05 (0084-0115; fw-m2, merged in 3ec96ce)

- A band at 0 W is outside the transmit ranges; every band is closed and every band limit 0 until
  the board sets them, and a configuration that does not decode closes every band (0084; 1e7f0df,
  c2d3800, 43d910b).
- The drive is capped from P-PWR-1 at every key, before RF (0085; 6a8ef02, 363fb7e, f6e585a,
  a568a1a, 9127104), and one drive path serves every TX source, REDUCE lowering the drive in force
  (0086; 5ebd15d, a7f6b0d, 36f69be).
- The arm opens nothing: the TX path check runs whenever unkeyed, paused only while keyed and
  while a key or unkey sequence has a pin out; the watchdog task's hold check then leaves out only
  the key sequence's pins (0088; 692d411, 81ce3d5, 70ae10b, 48076ab, 52082b0).
- No separate start-up self-test; code 18 reserved (0089; 7f18d80). Sensors judged only once
  record `tx` bit 4 is 1 (0090; 0f710f7). Under-voltage while unkeyed holds the inhibit (0091;
  f7d8416). The WARN hysteresis, inhibits judged again after a start, what counts as a trip
  (0107; e42f3de, d8d9205).
- Unit and board values: a set holds unit values only (0094 (b); c655c83, c74745d). The P-SEN-1
  and P-PWR-2 encodings, the sensor laws per band, and the other Table P-1 encodings checked in
  `SET_CALIBRATION` (0095, 0106; 006d89f, a97ae07, 309dffd, b8f89a8, a2b68a4, 842930b, 5490f75).
  GET_SENSORS_RAW 0x0063 (0098; 1575ff5, f00433b). P-SEN-6 temperature and current laws (0102;
  7bbb451, 1283b83).
- The front end on level 1: ANT_SELECT (0099; be1b56a), ATU_MODE (0100; e750fd4), byte 1443 and
  register group 6 once P-RF-4 is set (0101; 1300be9, 81aced0), tuned ATU states in RAM per band
  and antenna (0103; 83f38aa, 5f13e71).
- A store map with each build, and every compaction logged with its cause (0104; 784402a,
  13fddbd, 35c9cec, 9713544).
- A stop packet stops the session and changes nothing else (0108; b298870).
- The measurement build: `SET_MEASUREMENT_FLAG`, the arm under the flag with the provisional
  limits and a 30 s TX time, the drive cap, the power cap per band, the bias from P-PWR-5 of the
  set (0105, 0112; f23d75e, b80fe8b, e4d7d3a, 78ed4bc, c95f54b). A release holds none of its code
  and answers 16 (1c000bb).

### The run-time TX path (M4, S2; fw-m3, PLAN 33)

TX stays locked through every step: both `main.rs` assertions, the closed FPGA bus gate, and
`NOT_CALIBRATED` on every arm.

- S2-1: what each key and unkey step moves (`keyseq::key_moves`, `unkey_moves`, `send_moves`:
  safe-state pins and buses), and a compile-time check that the pins the steps move are all in
  the safe state and that those the watchdog's hold check judges are exactly
  `safe_state::KEY_SEQUENCE_PINS` (`keyseq::moves_exactly_the_key_sequence_pins`). Chain B's
  output enable and latch are named in the safe state (`CHAIN_B_OE`, `CHAIN_B_LATCH`) (c7f00f4).
- S2-2: `BoardRf::key` and `unkey` run `keyseq::run_key` and `run_unkey` with the board's
  `safe::KeySequence`. It refuses every key step (none is written yet; `run_key` already stops at
  `FactsPending`), and an unkey step puts its pins back at their safe levels
  (`keyseq::safe_level_writes`) before the safe state is re-applied (33618ff).
- S2-3: the drive to DAC channel 1, host side. `Keyer::drive_level` gets the drive in force before
  every key (for the source about to key, capped as 0085 says) and at every pass while keyed;
  `keyseq::drive_code` is the law from the drive level 0-255 to the 10-bit code (linear, the
  firmware's choice: P-PWR-1 is measured through it); `keyseq::DriveWriter` writes it only from
  the key sequence's RF step, each change while keyed, and 0 first at the unkey. The board has no
  SPI2 PA DAC writer yet, so `BoardRf` takes the default `Keyer::drive_level`, which writes nothing
  (5c438dd).
- S2-4: the bias settle time is a pin fact (`PinFacts::bias_settle_us`, `None`: HIS-12), and it
  joins the key latency (0088 item 4): `keyseq::key_settle_us` is the longer of `t_settle` and the
  bias settle, and `run_key` takes the relays' timing and refuses with nothing moved without it
  (`FactsPending`) or when `t_rf_off` plus that settle is over 98.75 ms (`LatencyOver`).
  `BoardRf::key` passes no timing yet (77c8ae3).
- The drive law (spec 59e4239): `keyseq::drive_code` is the reference, the same in the release
  and the measurement build; a host test pins its values and that `keyseq.rs` has no
  feature-dependent code, run in both builds (2678fe6).
- The settle step's length (spec ed0cc27): `relays::settle_in_force_us`, the longer of `t_settle`
  and the bias settle time, takes `t_settle`'s place in B10.5's 98.75 ms bound
  (`Timing::within_key_latency`, so `calset::relay_timing`; `keyseq::within_key_latency`) and in
  P-RF-3 mode 1's guard time under the measurement flag (`provisional_rf::mode_1_t_rf_off`).
  Unchanged while the bias settle time is unknown (HIS-12) (c67d856).
- S2-5: the relay actuator, host side. `Keyer::relay_state` gives the keyer each state the relays
  are commanded to, on the same call that commands them (`KeyPath::sync_relays` at the end of
  `on_high_priority`, `tick`, `poll_relays`, `on_sample`, `atu_tune` and `rx_state_changed`, which
  now takes the keyer); `keyseq::chain_a_frame` gives a TX state's chain A frame, the band's
  filter bit alone with bit 7 clear, none for a receive state or an unknown bit. The board has no
  SPI1 outside a measurement build's `RF_PATH_TEST`, so `BoardRf` takes the default, which writes
  nothing; chain B waits for P-RF-1 and the HIS chain B bits (918e5ce).
- The PA DAC word (S2-3, board half, host side): `keyseq::pa_dac_word`, HIS 85's REVERSE-low
  format with two padding bits (his/next 5c3fc6ce), channels 1-8 only, codes up to 1023 (cf6a04f).
- The PA DAC on SPI2 (S2-3, board half): `board/app/src/pa_dac.rs`, the one module that names
  SPI2 and its pins (PB13 SCK, PB15 MOSI, PB12 LD), installed in every build and inert until its
  first write (none in any product image while TX is locked). The SPI1/2/3 kernel clock is per_ck
  (HSI) in every build now, not only in a measurement build. `crates/layout/tests/forbidden.rs`
  gets a second exception, for `pa_dac.rs` and its install line only (1c2aa70).
- The drive wiring (S2-3, board half): `BoardSequence` in `main.rs` runs `safe::KeySequence`'s
  steps and writes DAC channel 1 through `pa_dac::write_drive` at the RF step, before RF, and 0 first at
  RF off; `BoardRf::drive_level` writes each change while keyed, and takes the board to the safe
  state if a write fails. `keyseq::DriveWriter::at_unkey` now gives a write only after an RF step,
  so an unkey or session end in a build that never keys leaves SPI2 untouched (2fe7b7e; an
  unused import removed in 4ba0a84).
- S2-4, board half: `Keyer::key_timing` gives the keyer the relays' P-RF-2 and P-RF-3 (or `None`
  without relays) just before every key; `BoardRf` keeps it and `run_key` judges the key latency
  with it, instead of `None` (fca1156).
- SPI1's one owner (S2-5, board half): `board/app/src/spi1.rs`, in every build, inert until its
  first transfer; a byte and its latch pulse in one critical section, so chain A, chain B and the
  ATU latches cannot interleave on the shared bus. A measurement build's `RF_PATH_TEST` now writes
  through it (`rf_path.rs` no longer names SPI1). `forbidden.rs`'s first exception moves to
  `spi1.rs` and its one install line, and `rf_path.rs` takes nothing from `pac` (3d6da99).
- The relay write (S2-5, board half): `BoardRf::relay_state` latches a TX state's chain A frame
  over SPI1 with one rising edge of PA11 (`safe::chain_a_latch_pulse`), PA10 untouched;
  `keyseq::ChainALatch` lets a key follow only a latched TX frame, so a failed transfer or a band
  with no known bit is refused at the key. A release holds no chain A bits (P-RF-1), so it writes
  none; a measurement build uses check 0.7's (`provisional_rf::CHAIN_A_BIT`) (c372db8).
- fw-m2's review of the TX path, F1: the PA DAC's driver writes only the drive channel
  (`pa_dac::write_drive`); a build check keeps `pa_dac::` to main.rs's install line and drive
  writes, and pa_dac.rs to SPI2 from `pac`. The `DAC_BIAS_LAST` comment says a bias write must
  record its values there (a88701a).
- fw-m2's review, F4: `safe::chain_a_latch_pulse` is named only as the latch argument of
  `spi1::shift_then` in main.rs, and `spi1::shift_then` only in main.rs and rf_path.rs (a build
  check), so no PA11 pulse latches a byte other than its own frame (16b5b81).
- fw-m2's check of F1 and F4: the build check also refuses a renamed import (`as` after
  `pa_dac`, `spi1`, `write_drive`, `shift_then` or `chain_a_latch_pulse`), names `write_drive`
  and `shift_then` outside their modules only as `pa_dac::write_drive(` and
  `spi1::shift_then(`, and keeps pa_dac.rs to reading SPI2's status and one transfer of the word
  `pa_dac_word` builds for the drive channel. The M4 plan's N2 gives the drive change's delay as
  about `TICK_MS` (2 ms) plus one pass.
- fw-m2's integration check, I1 (B11.7): SPI1's byte and latch and SPI2's word no longer run
  inside a critical section, which held off the DRDY interrupt for up to about 17 us; they lock
  with a thread-mode mutex and refuse a call with interrupts masked, the end-of-transfer wait is
  bounded in time (100 us), and SPI2 runs at 4 MHz (within HIS 85's bound). A build check keeps
  every critical section in the board crates free of SPI transfers. I2 (one builder of the FPGA's
  0x01 frame, the DRDY reader paused around key-step FPGA writes) is recorded in the M4 plan.
- SAFETY.md says why a `safe::reassert` between chain A's byte and its latch is safe (PA10 high
  disables the outputs, PA11 untouched, the latch pulse drives PA11 alone); a host test and a
  build check pin it.
- fw-m2's review of 4a88615 and 31bac29: `safe::drive` and `safe::input_pull_up` do their GPIO
  configuration read-modify-writes in a short critical section, and so does each SPI bring-up's
  pin configuration (`pin_config`), so the TX path check's reassert cannot be undone by a stale
  write (R1); a transfer from a handler is refused (N1); the end-of-transfer wait reads the time
  before TXC (`keyseq::bounded_wait`, host-tested), so a preemption cannot fail it (N2).
- The FPGA's 0x01 configuration frame has one builder, `rx_frame::ConfigFrame` (fw-m2's I2): the
  receive frame and, over byte 0, the transmit enable bits a key sequence will set (refused today:
  the HIS gives no bits). The board writes only its frame; a build check keeps it that way. No
  change to what is written today.
- The key steps' 0x01 write (`rx::key_frame`): through the one builder, with the DDC0 reader
  stopped before the write (`keyseq::write_key_frame`, host-tested);
  refused without the bus permit or the HIS's transmit bits, so it writes nothing today and is
  not yet called.
- A PA DAC drive write that fails while keying (at the RF step or at a drive change) raises
  INTERNAL_ERROR, logged as "internal error pa_dac": the fault entry unkeys and drops the arm
  until a reset (spec 5fdd109, T-A3-79; fw-m2's F2), no bare safe-state reassert any more; the
  failed code does not count as written. Unreachable today (no key step runs).
- The unkey turns RF off at once (the drive to 0, then the transmit bits off at the FPGA through
  the one 0x01 builder) and moves SEND, the T/R lines, the bias and chain A back only once RF is
  gone (`t_rf_off` or `P_rf_off`), judged at each later pass (`keyseq::UnkeyRun`,
  `Keyer::unkey_poll`; fw-m2's F3); a key is refused while it waits. Every unkey in this build
  follows no RF step, so it still runs whole at once, as before.
- In threshold mode the unkey's wait for RF gone ends with no reading `t_rf_off` after the unkey
  (spec 7421728), and with a reading at or above `P_rf_off` until `t_reset_wait` it raises
  RF_NOT_KEYED and waits on; nothing moves back to receive while RF is present (fw-m2's K3).
- The unkey's wait in threshold mode goes by the last forward reading since the unkey: one sample
  without a reading no longer ends it while the last reading was at or above `P_rf_off`; only no
  reading since the unkey counts as the sensor lost (fw-m2's K3a).
- The 0x01 builder takes a change only once its frame is on the bus; an RF off that does not reach
  the FPGA while RF was on raises INTERNAL_ERROR ("internal error rf_off") and is tried again at
  each pass, nothing else moving until it succeeds (fw-m2's K2); in threshold mode a reading below
  `P_rf_off` ends that retry (RF measured gone; fw-m2's K2a). Unreachable today.
- The transmit bias at the key (S2-6; coordinator, 10 Dec): `BiasAndChainA` writes this key's
  `KeyPermit::bias` (P-PWR-5 of the calibration, 0112) to DAC channels 2, 7, 8 after the 0 words
  and PB14 high (`pa_dac::write_bias`, its one caller), recorded in `safe::DAC_BIAS_LAST` before
  the result is looked at; a failed write stops the key (run_key unkeys: the 0s written back).
  Reached only with complete pin facts: never in a release or measurement build.
- out-emu-keys/'s sums file is EMU-SHA256SUMS (spec b4b9290, Annex P "Emulator test builds"),
  never named as the release's SHA256SUMS; a guard checks it.
- fw-m2's review of 1f205077: K1, the emu-keys missing-identity branch no longer re-applies the
  safe state while a key run is under way (as the Err branch): the key path's unkey puts the pins
  back in order and the bias record to 0 first; K2, the net task wakes when a key's settle ends
  (`KeyRun::settle_end_us`, `key_due_ms`), so the key lands at that pass, not up to a sleep later
  (B10.5).
- emu-keys's step log (T-A3-80; spec 2aa22ac; coordinator, 10 Dec): each key and unkey step
  `BoardSequence` takes goes into a 16-entry FIFO (`emu_keys::StepQueue`, host-tested), drained by
  the net task in order into READ_LOG as "TEST emu-keys step: NAME" before the same pass's fault
  entries; a full queue gives one overflow entry. Names: bias-and-chain-a, tr-and-rx-att, settle,
  send, rf-delay, rf; rf-off, rf-off-failed (first failure only; a retry that takes logs rf-off),
  bias-safe, rf-gone, send-released, tr-bias-chain-a-back, deferred, pins-back. Emu-keys only.
- The emulator DDC0 build (0134 (a); fw-m4): the feature `emu-ddc0` (it sets the safety crate's
  `emulator-fpga-bus`; refused with measurement and with emu-keys; never in out/ or SHA256SUMS;
  c5b0b692). The bus permit is `fpga_gate::EMULATOR` (0134 H1) only while the emulator's identity is
  present, read in `fpga_gate::permit` at every bus access; absent, the gate stays closed and the
  build logs why once (227058ce). Its simulated P-RX-2 `rx_frame::EMULATOR_PRX2` (0134 H2-H6;
  spec 96780c9, 2660af7): 192, 96 and 48 kS/s, byte 23 the rate index, P-RX-2's other bytes 0, the
  host's DDC0 word at offset 1 (c0a7cb2e). As emu-keys (B4, B5): header mark `MARK_TEST_IMAGE`
  (`IMAGE_MARKS`), the start line "TEST emu-ddc0 build: ..." in `NOT_RELEASE` and FORBID, discovery
  byte 23 non-zero, refused by the product image check, for a first install, at boot and in an
  update off the emulator; `build.sh --emu-ddc0-image` (or G7250_EMU_DDC0_IMAGE=1) writes
  out-emu-ddc0/ with both slots, merged-emu-ddc0.elf, its own BUILD.txt (marker
  `emu_ddc0_build: true`) and EMU-SHA256SUMS.
- Each emulator folder's sums file is EMU-SHA256SUMS (out-emu-keys/ and out-emu-ddc0/), never
  SHA256SUMS, so it is never taken for the release's (Annex P "Emulator test builds", spec
  b4b9290); a layout test pins it.
- B11.7's planned discard (spec f4f38b4, narrowed by b7d6d47; fw-m4): the key or unkey
  sequence's own discard is the pause with the reader stopped, the skip of at least one number
  without byte 30 bit 0. A ring overflow happens only while the reader runs, so whichever clear
  absorbs it, the key frame's included, it is an unintended loss: bit 0 plus `rx_lost` (7fcc8bab).
  87b176a3's hold mark (`rx::hold_begins` at BiasAndChainA and the unkey's RF off,
  `RxBoard::hold_mark`, `Ring::lost_waiting`), which called an overflow after the sequence began a
  planned discard (fw-m2's P1), is removed: under b7d6d47 no overflow is planned, and since
  fw-m3's 1f205077 the key sequence no longer holds the net task (6b266ad7, 87b176a3; removed in
  the commit after 7fcc8bab).
- The emulator keying images (0129 (a); coordinator, 10 Dec): `build.sh --emu-keys-image` (or
  G7250_EMU_KEYS_IMAGE=1) writes out-emu-keys/: both slots, a merged boot-plus-slot-A ELF for
  the emulator, BUILD.txt (`emu_keys_build: true`) and its own sums file, after the image checks
  of out/ and the product text check refusing each; never in out/ or its SHA256SUMS (out/BUILD.txt
  is checked for the marker), reproducible with --repro.
- Boot stages built before 89f8af03 do not refuse a test-marked image (fw-m2's review of B4 and
  B5, N2): none was released, and the first-install file and update packages already refuse a
  marked image (B4), so no such boot stage can start one by those routes.
- The boot stage and the update path refuse a test-marked image without the emulator's identity
  (0129 (a) item 2; S2-6, step B5): `g7250_update::image::check_for` (the A1.8 check, then
  `Check::TestImage`, log word `test-image`) at every start (boot stage), verify (`Running::
  on_emulator`) and judgement of the other slot, the identity read by `g7250_board::emulator::
  present` (HIS 10: 0 on the Main). `g7250_safety::emu_keys` is in every build for this. A
  release image carries no mark, so their answers are unchanged.
- The emulator keying build's marks (0129 (a) item 2; S2-6, step B4): header byte 30 `marks`, bit 0
  `MARK_TEST_IMAGE`, set at compile time by the emu-keys app alone (`IMAGE_MARKS`; the image CRC
  covers it); g7250-imgtool refuses a marked image for a first install and a package
  (`not_a_test_image`); its start line "TEST emu-keys build: ..." is printed and logged once, and
  "emu-keys build:" joins `NOT_RELEASE` and check-no-test-text.py's FORBID; discovery byte 23 is
  set as for a measurement build. build.sh checks the emu-keys image is refused, by text and by
  its mark, in its own target dir.
- The key sequence over passes (fw's F2 on 70b03154, fw-m2's B-2; as the unkey since F3):
  `keyseq::KeyRun` takes the checks, `pins_out`, `BiasAndChainA` and `TrAndRxAttenuator` at once
  and the rest once the settle (`key_settle_us`) has passed, at a later pass; the net task never
  spins, so it reads port 1027 (B2.3, 0054) and the other tasks run. `Keyer::key_pending` tells
  the key path; it keeps the edge (`key_wait`), the core keeping the transmission, `TX_STATE`
  bit 0 clear, and at each pass (`poll_relays`) asks the core again (the request still asserted,
  the key rule holding) and the board goes on; a release, a refusal, an unkey or a drop gives it
  up and the board unkeys at once (RF never came on). `run_key` is `KeyRun` at once.
- The A3.9a key steps (S2-6; coordinator, 10 Dec), for every build, reached only with complete
  pin facts (`keyseq::IN_FORCE`; a release's and a measurement build's are incomplete, so
  `run_key` takes no step and nothing moves): `BiasAndChainA` writes the bias channels 0 while
  PB14 is low, then PB14 high and PA10 low (`keyseq::key_level_writes`), chain A still holding
  the relays' TX frame with bit 7 clear; `TrAndRxAttenuator` moves the T/R elements together
  (coordinator, 10 Dec): the T/R lines at their TX levels, then chain A's frame with bit 7 set
  (`ChainALatch::key_frame`; PA11 and chain A moved to this step in `keyseq::key_moves`); a
  compile-time assertion keeps the HIS's RX-attenuator fact from landing without chain B's write; `Settle` waits `keyseq::key_settle_us`; `Send`, `RfDelay` and the transmit enable go
  through the FPGA, no-ops logged in emu-keys (the gate closed; SEND on the FPGA), with no path
  elsewhere; `Rf` writes the drive first. After a key reached its bias step, the unkey's
  `TrBiasChainABack` writes the bias channels 0 and chain A's frame with bit 7 clear. In emu-keys
  RF off is a no-op whose result is the emulator's RF-off word (T-A3-80). The bias codes
  (P-PWR-5) follow in their own commit; until then the bias stays 0.
- emu-keys: `BoardRf::relay_state` writes chain A's simulated frame (SPI1, the PA11 edge) only
  once the emulator's identity is seen, so no simulated pin fact moves an RF pin outside the
  identity check (gate review 32, W1); chain A stays not latched until then. Bands 6 to 9 share
  the simulated chain A bit 6 (D3). build.sh runs the emu-keys host tests (T1).
- emu-keys's simulated values (0129 (a); S2-6, step B2): the board values of the freeze rule
  (`calset::values::BUILD_P_*`), the reference model's simulated ones byte for byte (tb/v1.1
  7e7ea26); `freeze::BUILD_HOLDS` every board id, P-RF-1, P-RF-5, P-TX-1 and P-SYS-9 by name;
  P-RF-4 (0, 10, 20 dB) and P-ANT-1 (default 1) simulated; the pin facts the board keys with,
  `keyseq::IN_FORCE` (the HIS's `FACTS` in every other build), complete with simulated ones
  (`emu_keys::FACTS`: SEND on the FPGA, a no-op); chain A bits per band simulated. The two
  main.rs locks stay as they are in release and measurement builds; emu-keys has its own
  assertion that the key path checks the identity. Unit values still come from the stored set.
- emu-keys's key-path guard (0129 (a) item 2; S2-6, step B3): `BoardRf::key` reads the emulator's
  identity word at every key, before the key sequence (`g7250_safety::emu_keys::may_key`; a 32-bit
  read of 0x58024BFC, PWR undefined space, 0 on the Main, [HIS] HIS 10, his/next a2409b1c; the
  emulator answers 0x4737454D). Absent: nothing keys, the safe state is re-applied, and the net
  task logs "TEST emu-keys: no emulator identity ...". T-A3-80's RF-off word (0x58024BF8) is read
  by the same module. Only in the emu-keys build.
- The emulator keying build, `emu-keys` (0129 (a); S2-6, step B1): the feature in the app, safety
  and radio crates, refused with `measurement` and with `emulator-fpga-bus`; build.sh builds it
  as a check only, nothing of it in out/ or SHA256SUMS; its log lines carry the TEST mark. A
  guard test keeps every other feature and build from reaching it. Nothing in it yet.
- A3.9a item 1c (0131, T-A3-80): an RF off that fails while RF was on raises INTERNAL_ERROR
  `rf-off` (was `rf_off`) and takes the bias safe at once, PB14 low then the bias DAC channels
  2, 7, 8 to 0 (`pa_dac::write_bias_zero`, code 0 only, its one caller recording
  `DAC_BIAS_LAST`); RF gone counts from that moment, in guard mode `t_rf_off` after it (was:
  after RF off succeeded), then SEND, T/R and chain A; the write stays owed. Unreachable today
  (every unkey here follows no RF step).
- RF off still owed when K2a ends the run (the builder keeps the transmit bits) is tried again at
  each pass until it succeeds, the bits cleared only then, and no key is taken meanwhile (fw-m2's
  N1 on K2a). Unreachable today.
- A key or unkey's own 0x01 write leaves the DDC0 reader off for the DDC0 pass to restart, so the
  gap shows as a planned discard: the partial packet dropped, at least one number skipped, no byte
  30 bit 0 (spec 7421728; fw-m2's K1); radio test `key_frame_discard.rs` runs it through
  `Ddc0::pass`.
- A key path test of T-A3-79's fault entry: INTERNAL_ERROR acts at the next pass, with unkey
  reason 5, drop reason 6, class 2 and no re-key (fw-m2's K4).
- Gate review 18 (HIS 85 "SPI2", S1): PB14 low is the safe state's first step, before the output
  enables PA10 and PH10; the reset plan applies port B first.

### The decisions accepted after 0134 (0132, 0133, 0135-0138)

Accepted by ON8ST after 1.1, each (a): 0132 and 0133 on 2026-12-09, 0135 on 2026-12-11, 0136 and
0137 on 2026-12-12, 0138 on 2026-12-13. Not measured on a radio. Where a row needs a board value
(P-SEN-2, P-PWR-2), it judges nothing in a product image until the build holds that value; only the
emulator keying build holds simulated values for it.

- 0132, the 100 ms bound on stopping the streams (B5.4): no stream packet is sent after a stop,
  the watchdog's standby or another session end, since `P2::tick` ends the session before any send
  in the same pass (b9e87775); the first DDC0 pass after it sends nothing and counts no loss
  (fb6f1a36, b11d859e); after a CH394 software reset the session ends before anything more goes
  to the owner (73a5ed6f, fw-m4). The A2.4 copies to an old owner are not cut short (0132's note).
- 0133, the destinations and sources the rate limits track (B4.4 item 2, A1.10): the unasked
  record's 4 destinations plus one shared entry for untracked ones (4b00083e); management sources
  with no entry share one window of the per-source limit, so a full table locks no one out
  (13fca427, before 0133 was accepted; 42e0c391 cites spec dc9f014).
- 0135, the authentication-failure addresses tracked (A1.10): 16 addresses, none evicted while
  its 34 holds, untracked addresses counted in one shared entry with its own 34 (6aa6e5e8); an
  address taking a freed entry starts with no failures (5417d70b).
- 0136, a P-PWR-1 whose power falls with drive: does not decode (48 at `SET_CALIBRATION`, not
  held at start, `NOT_CALIBRATED`); a flat top is taken, and the cap on a flat top at *L* is its
  lowest drive (A3.4 rule 4; 7ffe8cfb). Under the measurement flag a band without a map keys at
  the flag's drive cap (c67f26b9).
- 0137, plausible sensor ranges in P-SEN-2 (Table P-4, Table A3-2): each P-SEN-2 entry carries a
  raw range, low below high (else 48), and the sensor plausibility row judges raw words, missing,
  out of range and stuck, from the build's P-SEN-2 (6072c7f3; fw-m2's test gaps on it are in
  31498150, which also filters P-SEN-4). Since spec 282ebbfa (0137's scope) the row judges every
  sensor P-SEN-2 lists, of any kind and index, and no other (`calset::plausibility_of`; 656039e4).
- 0138, a PA temperature limit at or below T1 or T2: a T3 in force (`LIMIT_PA_TEMP`, tag 10) at or
  below T2 or T1 lowers them in force; T4 unchanged, nothing stored (736638d5).

### Management, store and update (M5)

- The log kept over resets: the start entry and the boot lines by the boot stage, one reading of
  the reset flags (A1.7; 0068; 9df285c). READ_LOG marks a page with more entries (481c8ab).
- The update path of 0067: UPDATE_VERIFY in three checks, blocks sent again, the staging mark and
  IDENTIFY tag 9, the boot stage's refusals, test packages (A1.8; 8096333, baa8e65). A failed
  staging write lets a new UPDATE_BEGIN in (4e567d2). The trial limit and the abandonment act
  within 100 ms (0073; 09a680e). Package files are named g7250-<version>-slot-<a|b>.g7pk (0071;
  2ec6396).
- The store and the secret: the old secret does not stay in flash, and a factory reset is
  finished at the next start (0069; dd4dee6). The start check erases only with a complete live
  generation (fbc88db, 229ace2). C-3 limits that may be lost never come back looser, and a
  loosening is logged (0072; 1dcaca2, 32e0801). A factory reset keeps the C-3 limits (9a8d6d0).
  Store::reserve refuses when a compaction cannot free the room (50eaabb).
- Network configuration: a stored C-1 at start (bff8cce); a C-1 change that keeps the address is
  applied in place (b656748); a change into DHCP mode keeps the address in use until a lease comes
  (0082; 354b4e5, 216cc78); a conflict on a static address goes back to the previous
  configuration (A1.6 C-4; 0049; 913b06b); DHCP again after a DHCPDECLINE (0083; bfac971); the
  server's lease and T1/T2 are kept, with no 60 s floor (A1.11; 606be2d); a Set IP is stored as
  C-1 and logged with its source (B3.9; 512764a).
- The write session: its idle time runs again from the reply (0077; ca6f959); an address change
  ends it and drops the challenges and stored replies (0074; 6bf263d). The reply rate limits are a
  real one-second window (A1.10; 2b84aa1). GET_STATS lists Table M-6 first, every name at most 16
  characters (0074; b51ed31, b992538). gap_1027 and gap_1029 are counted (B11.6; 6db3cbd).
- Time goes on over flash work: uptime lost nearly every erase and could step back (faac704).
- Flash and kept RAM are read with bus faults ignored and judged by the flash ECC flag and the
  BusFault status (9db7bf7, eb81338); every programmed flash word is read back (2073262).

### Robustness of the image

- The stack margin of the application from 5104 to 31 744 bytes (31 172 after B11.15): the management server and P2
  made in place in their statics, no large effects held across awaits (943d1f6, 8a00607,
  93a943c). The DDC0 ring's counters run modulo 2N, so the position does not jump at a counter
  wrap (288da1a).

### Build and checks

- The compiler pinned to rustc 1.100.1, so every builder makes the same images (87b840f).
- build.sh starts from an empty out/ and checks that out/ holds exactly what SHA256SUMS lists
  (bf268ba). It reports flash and RAM per image against a budget, read from the linker scripts
  (6e0c484, 564c0f1).
- check-no-test-text.py: no "TEST " text in a product image, and every text behind a test
  feature carries the marker (1fd8d74, 2398a10, 2c6c833). It also forbids "compaction (forced)"
  ahead of 0104 (then proposed, accepted 2026-12-05), so that fw-m2's prep branches could not
  bring it in (57aaf42); 0104 then left the forced compaction out of a release build (2cf64a3,
  a0f170a).
- build.sh --repro builds the committed tree at a fixed path, so any builder gets the same sums,
  and out/BUILD.txt records how to rebuild and compare (740bb8b); the guard counts only tracked
  changes (6f8d7b8). The built .g7pk packages go through the update path the radio runs (A1.8;
  af65bf3).
- build.sh runs the measurement build's host tests and builds it as a check, nothing of it in
  out/ (0105; 6e88881).
- The checks that run on every ELF: RAM functions, FAULTMASK windows, kept RAM, the stack, the
  DDC0 ring in DTCM, the fault vectors, the safe-state margin (20 µs), no test text, the size
  (`ARCHITECTURE.md`, section 7).

### Tests

- Fixed-seed fuzzing of every receive parser, with properties beyond "no panic": short packets,
  drops and echoed ids, incomplete pairs, no stuck state after any bytes (a03c310, a9741f1).
- A host soak of the P2 and management stack over one simulated hour (f8c216f).
- Power cuts at every flash word and erase of an update, trial, confirmation, rollback and marked
  transfer, with the calibration set and the secret intact (b22b56d), and the kept counters over
  the update's starts (85304bb).
- Boundary tests at every threshold of the safety crate, from a mutation sweep by hand (f08d5cc;
  `tools/boundary_mut.py`, ad95e92), and of the layout and ch394 crates (abeda76; the sweep of all seven crates in
  `docs/boundary-sweep.md`).
- Untested paths closed from the coverage report and the coverage audit (1b0a33e, fe3bd06,
  622f00c, 102ad96, 6b6198d, 483be8c, a904cbf, e01a3d3, a9f33c9).

### Documents

- `ARCHITECTURE.md` (the map of the code), `SAFETY.md` (each hazard, its rule and its tests), and
  the README's install, update and restore steps (6e0c484, dca1af2, 2e2e949).
