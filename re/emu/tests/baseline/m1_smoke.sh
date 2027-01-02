#!/bin/bash
# M1 scaffolding smoke test (image-independent).
#
# Verifies the parts of M1 that do not need the decrypted image:
#   1. observe.py  — strict/hang/heatmap logic self-test
#   2. ch394.py    — A1.12 default-IP register logic self-test
#   3. the Main platform loads on the pinned Renode with the 320 KiB AXI SRAM
#      override (the Main-specific memory map, not the H743 base 512 KiB)
#   4. observe end-to-end: enable logging, poke RCC/PWR, parse the real log clean
#   5. m1_run.py   — refuses cleanly when no image-map is configured (exit 2)
#
# Run from anywhere:  bash tests/baseline/m1_smoke.sh
set -u
cd "$(dirname "$0")/../.." || exit 2
REPO="$PWD"
RN="$REPO/tools/renode-1.17.0/Renode.app/Contents/MacOS/renode"
OUT="$REPO/.private/m1"; mkdir -p "$OUT"
fail=0
ok()   { printf '  ok   %s\n' "$1"; }
bad()  { printf '  FAIL %s\n' "$1"; fail=1; }
# a one-line check writes its output to $CL; on its failure keep() prints the last 20 lines under the FAIL line (2026-12-21,
# the coordinator after rcc_ccip failed in job-krs's smoke with no reason text) and keeps the whole output in
# $OUT/fail-<n>.log; a passing check's output is overwritten by the next
CL="$OUT/check.log"; nkeep=0
keep() { nkeep=$((nkeep + 1)); cp "$CL" "$OUT/fail-$nkeep.log"; tail -20 "$CL" | sed 's/^/       | /'; }
# The step load gate (2026-12-31, the coordinator: hds28b's smoke started at load 8 and ran at 36 to 78 for most of
# its steps, and the host-time rows failed there). Each step's header comes through step(): it prints the step before's
# end and this step's start, each with the time and the load (1, 5, 15 min); with G7250_SMOKE_STEP_GATE=<n> a step
# first waits, sampling every 60 s, until the 1- and 5-min load are both under n (a step never starts above it; one
# already running is judged with its loads beside it). Without the variable no wait.
STEP_GATE="${G7250_SMOKE_STEP_GATE:-}"
step_open=0
_load() { sysctl -n vm.loadavg 2>/dev/null | tr -d '{}' | awk '{print $1, $2, $3}'; }
_below() { _load | python3 -c "import sys; a = sys.stdin.read().split(); g = float(sys.argv[1]); sys.exit(0 if len(a) < 2 or (float(a[0]) < g and float(a[1]) < g) else 1)" "$1"; }
step() {
  local h="$1" t0
  [ "$step_open" = 1 ] && printf '  load at end %s %s\n' "$(date +%H:%M:%S)" "$(_load)"
  if [ -n "$STEP_GATE" ]; then
    t0=$(date +%H:%M:%S)
    if ! _below "$STEP_GATE"; then
      # gate 612 N1: a line at the wait's start, and a cap (G7250_SMOKE_STEP_GATE_CAP_S, default 43200) that stops the
      # smoke with the reason named
      local cap="${G7250_SMOKE_STEP_GATE_CAP_S:-43200}" w=0
      printf '  step gate: %s waits from %s, load %s, until the 1- and 5-min load are under %s (cap %s s)\n' "$h" "$t0" "$(_load)" "$STEP_GATE" "$cap"
      until _below "$STEP_GATE"; do
        if [ "$w" -ge "$cap" ]; then
          printf '  FAIL step gate cap: the 1- or 5-min load stayed at or above %s for %s s before %s (load %s at %s); the smoke stops here\n' "$STEP_GATE" "$w" "$h" "$(_load)" "$(date +%H:%M:%S)"
          echo "M1 smoke: FAILURES (step gate cap)"
          exit 1
        fi
        sleep 60; w=$((w + 60))
      done
    fi
  fi
  echo "$h"
  if [ -n "$STEP_GATE" ]; then printf '  load at start %s %s (gate under %s from %s)\n' "$(date +%H:%M:%S)" "$(_load)" "$STEP_GATE" "$t0"
  else printf '  load at start %s %s\n' "$(date +%H:%M:%S)" "$(_load)"; fi
  step_open=1
}

step "[1] observe.py self-test"
python3 harness/g7250emu/observe.py --selftest > "$CL" 2>&1 && ok observe || { bad observe; keep; }

step "[2] ch394.py self-test"
python3 models/devices/ch394.py > "$CL" 2>&1 && ok ch394 || { bad ch394; keep; }

step "[2b] i2c_devices.py self-test"
python3 models/devices/i2c_devices.py > "$CL" 2>&1 && ok i2c_devices || { bad i2c_devices; keep; }

step "[2c] power_model.py self-test"
python3 models/system/power_model.py > "$CL" 2>&1 && ok power_model || { bad power_model; keep; }

step "[2c2] r0_sim.py self-test (PW-1 predictions)"
python3 harness/g7250emu/r0_sim.py --selftest > "$CL" 2>&1 && ok r0_sim || { bad r0_sim; keep; }

step "[2d] bias_trim_plant.py self-test"
python3 models/devices/bias_trim_plant.py > "$CL" 2>&1 && ok bias_trim_plant || { bad bias_trim_plant; keep; }

step "[2e] spi_sink.py self-test"
python3 models/devices/spi_sink.py > "$CL" 2>&1 && ok spi_sink || { bad spi_sink; keep; }

step "[2f] control_i2c.py self-test (AIC3204 Control-peer + PCA9557)"
python3 models/devices/control_i2c.py > "$CL" 2>&1 && ok control_i2c || { bad control_i2c; keep; }

step "[2g] fixture calls over 10 s are recorded (no emulator)"
python3 tests/baseline/slow_calls_check.py > "$CL" 2>&1 && ok slow_calls || { bad slow_calls; keep; }

step "[2h] the stand-in's wait for a masked erase (no emulator)"
python3 tests/baseline/erase_wait_check.py > "$CL" 2>&1 && ok erase_wait || { bad erase_wait; keep; }

step "[2i] the dump check: a program, then a cut erase of the same sector in one boot (no emulator)"
python3 tests/baseline/dump_check_case.py > "$CL" 2>&1 && ok dump_check_case || { bad dump_check_case; keep; }

step "[2j] the bridge's host addresses fixed for the boot: a lease below .20, SUBR 0.0.0.0 (no emulator)"
python3 tests/baseline/bridge_hosts_check.py > "$CL" 2>&1 && ok bridge_hosts || { bad bridge_hosts; keep; }
step "[2k] host-to-chip frames with the destination IP (type 8) and in the capture; radio.former after a move; MACRAW frames (types 10, 11) (no emulator)"
python3 tests/baseline/bridge_frames_check.py > "$CL" 2>&1 && ok bridge_frames || { bad bridge_frames; keep; }
step "[2l] arp.peer in the bridge: probe answers, ordinary requests, defend, announce, type 12 for ip.conflict auto (no emulator)"
python3 tests/baseline/arp_peer_check.py > "$CL" 2>&1 && ok arp_peer || { bad arp_peer; keep; }
step "[2m] the bridge's reader thread never waits for the agent: a datagram behind a DHCP message passes at once, dhcp.log times (no emulator)"
python3 tests/baseline/dhcp_reader_check.py > "$CL" 2>&1 && ok dhcp_reader || { bad dhcp_reader; keep; }
step "[2n] crash reports by pid: a report counts only with a pid of this run's Renode, another pid in the window is another process's crash (no emulator)"
python3 tests/baseline/crash_pid_check.py > "$CL" 2>&1 && ok crash_pid || { bad crash_pid; keep; }
step "[2o] port bases per lane: eight bases, disjoint used ports, eight Bridges at once, a pinned base held or invalid fails by name (no emulator)"
python3 tests/baseline/port_base_check.py > "$CL" 2>&1 && ok port_base || { bad port_base; keep; }
step "[2p] a split full run merged: the same counts and checks as one run, a missing or doubled test or a fixed-port skip a split error (no emulator; skips without a counted full run)"
python3 tests/baseline/merge_check.py > "$CL" 2>&1 && ok merge || { bad merge; keep; }
step "[2q] lane/multi_lane.sh: N lanes at once, each in its own tree, a host sampler, the summary with the overlap, a lane's failure the job's (no emulator)"
python3 tests/baseline/multi_lane_check.py > "$CL" 2>&1 && ok multi_lane || { bad multi_lane; keep; }
step "[2r] lane/run_info.py: a product run's bench commit (its extract against git, file for file) and emulator commit beside its result.json (no emulator)"
python3 tests/baseline/run_info_check.py > "$CL" 2>&1 && ok run_info || { bad run_info; keep; }
step "[2s] lane/serve.sh: one emulated G7250 held for a client outside the bench, reached from a host port, stopped by name (stand-in program, base 28250; skips without it)"
python3 tests/baseline/serve_check.py > "$CL" 2>&1 && ok serve || { bad serve; keep; }
step "[2t] a counted run's quiet and soft parts: the timing tests (lane/timing_tests.json) apart, each part named with its rgate mode, a test compared only in its own part (no emulator)"
python3 tests/baseline/part_split_check.py > "$CL" 2>&1 && ok part_split || { bad part_split; keep; }
step "[2u] sensor.raw: an ADC1 conversion result per signal, as given, cleared by clear or a reset (fake agent; the ADC model in Renode, no product image)"
python3 tests/baseline/sensor_raw_check.py > "$CL" 2>&1 && ok sensor_raw || { bad sensor_raw; keep; }
step "[2v] fpga.frame and fpga.rx: the last 0x01 frame and the RX tone of the FPGA model (fake agent; the model in Renode, no product image)"
python3 tests/baseline/fpga_fixture_check.py > "$CL" 2>&1 && ok fpga_fixture || { bad fpga_fixture; keep; }
step "[2w] DTCM at power-on: a pseudo-random pattern with its own seed, loaded at 0x20000000 as the AXI SRAM's (no product image)"
python3 tests/baseline/dtcm_fill_check.py > "$CL" 2>&1 && ok dtcm_fill || { bad dtcm_fill; keep; }
step "[2x] the flag fixed_ports (v1.12): in the endpoint where hosts[0] lists 1024 and 7250, nowhere else (no emulator)"
python3 tests/baseline/fixed_ports_flag_check.py > "$CL" 2>&1 && ok fixed_ports_flag || { bad fixed_ports_flag; keep; }
step "[2y] lane/full_gated.sh exits 1 when its run wrote no result.json (no emulator)"
python3 tests/baseline/full_gated_check.py > "$CL" 2>&1 && ok full_gated || { bad full_gated; keep; }
step "[2z] supply.sim (v1.12): every power-on after it starts the PWR model in mismatch or timeout until null (no product image)"
python3 tests/baseline/supply_sim_check.py > "$CL" 2>&1 && ok supply_sim || { bad supply_sim; keep; }
step "[2za] spoiled tests: load spoils in the quiet part; in the soft part only an error, a crash or a moved verdict under load (no emulator)"
python3 tests/baseline/spoil_rule_check.py > "$CL" 2>&1 && ok spoil_rule || { bad spoil_rule; keep; }
step "[2zb] sensor.set in raw form: the five names, while_keyed, not in HIS for engineering units (fake agent; the ADC model in Renode)"
python3 tests/baseline/sensor_set_check.py > "$CL" 2>&1 && ok sensor_set || { bad sensor_set; keep; }
step "[2zc] hw.trace pa_dac: every latched PA DAC word and the DAC reset as trace events (the PA plant in Renode, a stub agent)"
python3 tests/baseline/pa_dac_trace_check.py > "$CL" 2>&1 && ok pa_dac_trace || { bad pa_dac_trace; keep; }
step "[2zd] store.map: the build's store map from the image folder, checked against SHA256SUMS, verbatim (no emulator)"
python3 tests/baseline/store_map_check.py > "$CL" 2>&1 && ok store_map || { bad store_map; keep; }
step "[2ze] emulator.proposed: only with G7250_MODEL_PROPOSED (an uncounted trial), recorded by run_info (no emulator)"
python3 tests/baseline/model_proposed_check.py > "$CL" 2>&1 && ok model_proposed || { bad model_proposed; keep; }
step "[2zf] take_images: an image folder from its own SHA256SUMS only, test/ flattened byte for byte (no emulator)"
python3 tests/baseline/take_images_check.py > "$CL" 2>&1 && ok take_images || { bad take_images; keep; }
step "[2zg] mklist adds the bench's registered tests that its catalogue lacks (t_emu_a3, t_emu_b10) (no emulator)"
python3 tests/baseline/extra_tests_check.py > "$CL" 2>&1 && ok extra_tests || { bad extra_tests; keep; }
step "[2zh] docs/EMU-JOB-STATUS.md names every model and fixture, the format minor, the T-EMU count and the timing list (no emulator)"
python3 tests/baseline/status_doc_check.py > "$CL" 2>&1 && ok status_doc || { bad status_doc; keep; }
step "[2zi] G7250_RENODE_EXTRA: allowed Renode settings before start, recorded, never a counted run (no emulator)"
python3 tests/baseline/renode_extra_check.py > "$CL" 2>&1 && ok renode_extra || { bad renode_extra; keep; }
step "[2zn] G7250_BREAK_SYMBOLS: entry hooks by symbol (legacy and v0 mangling), registers and stack read only, never a counted run (no emulator)"
python3 tests/baseline/break_symbols_check.py > "$CL" 2>&1 && ok break_symbols || { bad break_symbols; keep; }
step "[2zo] ctrl.set present: the boot's state and the put-back beside absent and silent, refusals (no emulator)"
python3 tests/baseline/ctrl_set_check.py > "$CL" 2>&1 && ok ctrl_set || { bad ctrl_set; keep; }
step "[2zp] the CH394 runner log keeps its head and tail, the dropped span as one gap entry (Renode, the model alone)"
python3 tests/baseline/runlog_cap_check.py > "$CL" 2>&1 && ok runlog_cap || { bad runlog_cap; keep; }
step "[2zq] emulator identity: PWR offset 0x3FC reads 0x4737454D here, 0 on the chip (Renode, the PWR model alone)"
python3 tests/baseline/emulator_id_check.py > "$CL" 2>&1 && ok emulator_id || { bad emulator_id; keep; }
step "[2zr] rx.overrun, rx.late, rf_off.fail: the fixture server's forms and refusals; in Renode the CH394 and FPGA models alone"
python3 tests/baseline/rx_fixtures_check.py > "$CL" 2>&1 && ok rx_fixtures || { bad rx_fixtures; keep; }
step "[2zs] the any-burst shift limit: a shifted burst makes T-B3-36's pass or fail an error, not evidence (no emulator)"
python3 tests/baseline/shift_all_check.py > "$CL" 2>&1 && ok shift_all || { bad shift_all; keep; }
step "[2zs2] the agent request timeout: G7250_AGENT_ASK_S and a call's agent_timeout_s (1 to 25), taken, refused, waited, named in the result (no emulator)"
python3 tests/baseline/agent_timeout_check.py > "$CL" 2>&1 && ok agent_timeout || { bad agent_timeout; keep; }
step "[2zs3] T-A3-81's hp_last_taken: per trial end the last 1027 datagram taken, its read, the final stretch's first, lag, refusals, host delay; gaps kept (no emulator)"
python3 tests/baseline/hp_last_check.py > "$CL" 2>&1 && ok hp_last || { bad hp_last; keep; }
step "[2zt] lane/mklist.py --emu-build: only a marked emulator test build, absent packages left out, the runner's note (no emulator)"
python3 tests/baseline/emu_build_check.py > "$CL" 2>&1 && ok emu_build || { bad emu_build; keep; }
step "[2zu] the lanes' port spans free before a multi-lane run starts, a holder named; a busy pinned base waited out between tests (no emulator)"
python3 tests/baseline/span_free_check.py > "$CL" 2>&1 && ok span_free || { bad span_free; keep; }
step "[2zv] the RCC kernel clock selection registers kept as written, 0 after an MCU reset (Renode)"
python3 tests/baseline/rcc_ccip_check.py > "$CL" 2>&1 && ok rcc_ccip || { bad rcc_ccip; keep; }
step "[2zw] the ADC1 conversion trace (G7250_ADC_TRACE=1: channel, result, the agent's RF-on state and chain A's last frame; off by default) and a TSIZE 0 SPI1 byte reaching chain A (Renode)"
python3 tests/baseline/adc_conv_trace_check.py > "$CL" 2>&1 && ok adc_conv_trace || { bad adc_conv_trace; keep; }
step "[2zx] a row whose setup fails frees its ports at once (the lane's pinned base free for the next row); BUILD.txt build_prf3: none accepted (no emulator)"
python3 tests/baseline/setup_fail_check.py > "$CL" 2>&1 && ok setup_fail || { bad setup_fail; keep; }
step "[2zy] G7250_CH394_SOCK_DIAG: a socket's Sn_CR, Sn_IR and TX_WR accesses and its SENDs in a window, and the EXTI10 mask writes; off by default (Renode)"
python3 tests/baseline/sock_diag_check.py > "$CL" 2>&1 && ok sock_diag || { bad sock_diag; keep; }
step "[2zz2] cpu.stall: the thread or one handler held from S while interrupts run, release, one arm one stall over a reset, refusals; not offered without the need (Renode)"
python3 tests/baseline/cpu_stall_check.py > "$CL" 2>&1 && ok cpu_stall || { bad cpu_stall; keep; }
step "[2zz3] G7250_IRQ_PROBE: the windowed sampler at 1.37 ms, G7250_IRQ_PROBE_WORDS, exception-56 entries and returns, DRDY edges, NVIC ISER1 and EXTI IMR1; the light mode (10 ms, no hooks); the entry frame (G7250_IRQ_PROBE_FRAME) and its window-end dump; off by default (Renode)"
python3 tests/baseline/irq_probe_check.py > "$CL" 2>&1 && ok irq_probe || { bad irq_probe; keep; }
step "[2zz4] G7250_PC_HOOKS: a code hook at net_test's EXTI15_10 handler logs each hit with LR, PRIMASK, IPSR, the pending bits and the last DRDY service; a bad address left out; off without the variable (Renode)"
python3 tests/baseline/pc_hooks_check.py > "$CL" 2>&1 && ok pc_hooks || { bad pc_hooks; keep; }
step "[2zz5] G7250_DRDY_LATCH_CHECK: after each DRDY pulse with line 10 unmasked, EXTI PR1 bit 10 set (no drdy_unlatched on net_test's Fd); off without the variable (Renode)"
python3 tests/baseline/drdy_latch_check.py > "$CL" 2>&1 && ok drdy_latch || { bad drdy_latch; keep; }
step "[2zz] sensor.set while_keyed's RF on: the key, a bias and the drive above 0, ended by an RF-off word read until the next key latch (Renode)"
python3 tests/baseline/rf_on_check.py > "$CL" 2>&1 && ok rf_on || { bad rf_on; keep; }
step "[2zza] cw.log: the CW element word's stores logged with their radio time, decoded, only while the log runs; the fixture's commands (Renode)"
python3 tests/baseline/cw_log_check.py > "$CL" 2>&1 && ok cw_log || { bad cw_log; keep; }
step "[2zzb] bus.load with SPI6 timing: T-EMU-87's timed branch, the bus busy share after 20 echoes (Renode)"
python3 tests/baseline/bus_load_check.py > "$CL" 2>&1 && ok bus_load || { bad bus_load; keep; }
step "[2zzc] duc.fifo: the FPGA model's DUC FIFO filled by TX I/Q writes, drained from the key latch at 192 kS/s, an underflow held and resumed; the fixture's forms (Renode)"
python3 tests/baseline/duc_fifo_check.py > "$CL" 2>&1 && ok duc_fifo || { bad duc_fifo; keep; }
step "[2zzd] the ADC conversion time from the image's ADC clock (clock model ADCSEL, PLL2, CKMODE, PRESC, the /2), sampling time and resolution (Renode)"
python3 tests/baseline/adc_timing_check.py > "$CL" 2>&1 && ok adc_timing || { bad adc_timing; keep; }
step "[2zze] key.log's rf list: RF on at key and drive, RF off at the drive back to 0 or the key off or the DAC reset, from_rf paging, cleared at start (Renode)"
python3 tests/baseline/key_rf_check.py > "$CL" 2>&1 && ok key_rf || { bad key_rf; keep; }
step "[2zj] docs/FIXTURES.md: one section per offered fixture, in order, its options, no pin or register names (no emulator)"
python3 tests/baseline/fixtures_doc_check.py > "$CL" 2>&1 && ok fixtures_doc || { bad fixtures_doc; keep; }
step "[2zk] lane/serve.sh stop: not running for a stale pid, the stop file records who and why, the serve bench names it (no emulator)"
python3 tests/baseline/serve_stop_check.py > "$CL" 2>&1 && ok serve_stop || { bad serve_stop; keep; }
step "[2zl] the fixture server keeps taking connections after a transient accept error, and logs it (no emulator)"
python3 tests/baseline/accept_check.py > "$CL" 2>&1 && ok accept || { bad accept; keep; }
step "[2zm] G7250_TIME_SCALE: no pacer line unset, empty or 1; the TimeScale line at 2 and 4 (no emulator)"
python3 tests/baseline/time_scale_check.py > "$CL" 2>&1 && ok time_scale || { bad time_scale; keep; }
step "[2zf] lane/quiet_watch.py: a quiet part's T-A1-100, T-B4-19, T-B8-04 flagged more than 10 % over the host runs' maximum (no emulator)"
python3 tests/baseline/quiet_watch_check.py > "$CL" 2>&1 && ok quiet_watch || { bad quiet_watch; keep; }

if [ ! -x "$RN" ] && [ ! -f "$RN" ]; then
  step "[3-4] SKIP (pinned Renode not found at tools/renode-1.17.0)"
else
  step "[3] platform load: 320 KiB AXI SRAM + SPI1/2/3/6 controllers"
  cat > "$OUT/smoke_load.resc" <<EOF
mach create "main"
machine LoadPlatformDescription @platforms/g7250_main.repl
peripherals
quit
EOF
  LOAD_OUT="$(timeout 90 "$RN" --disable-xwt --console -e "path add @$REPO" \
        -e "include @$OUT/smoke_load.resc" </dev/null 2>&1)"
  if echo "$LOAD_OUT" | grep -q "<0x24000000, 0x2404FFFF>"; then
    ok "axiSram = 0x24000000..0x2404FFFF (320 KiB)"
  else
    bad "axiSram override not found (expected 320 KiB)"
  fi
  if [ "$(echo "$LOAD_OUT" | grep -cE 'spi[1236] \(STM32H7_SPI\)')" -eq 4 ]; then
    ok "spi1/spi2/spi3/spi6 registered"
  else
    bad "expected 4 added SPI controllers"
  fi

  step "[3a2] I2C1 mock-slave overlay loads (7 DummyI2CSlave on i2c1)"
  cat > "$OUT/smoke_i2c1mock.resc" <<EOF
mach create "main"
machine LoadPlatformDescription @platforms/g7250_main.repl
machine LoadPlatformDescription @platforms/g7250_main_i2c1_mock.repl
peripherals
quit
EOF
  if [ "$(timeout 90 "$RN" --disable-xwt --console -e "path add @$REPO" \
        -e "include @$OUT/smoke_i2c1mock.resc" </dev/null 2>&1 | grep -ciE 'DummyI2CSlave')" -eq 7 ]; then
    ok "7 I2C1 mock slaves (AXP223/EEPROM/codec/VC6) register"
  else
    bad "expected 7 I2C1 mock slaves"
  fi

  step "[3b] Tag regions apply (H72x-only + unmodelled DAC1/MDMA)"
  { echo 'mach create "main"'
    echo 'machine LoadPlatformDescription @platforms/g7250_main.repl'
    python3 harness/g7250emu/platform_extras.py
    echo 'echo TAGS_OK'; echo 'quit'; } > "$OUT/smoke_tags.resc"
  if timeout 90 "$RN" --disable-xwt --console -e "path add @$REPO" \
        -e "include @$OUT/smoke_tags.resc" </dev/null 2>&1 | grep -q "TAGS_OK"; then
    ok "TIM23/24, UART9, USART10, DAC1, MDMA tagged"
  else
    bad "Tag regions rejected"
  fi

  step "[3c] Control platform load: 512 KiB AXI SRAM + 32 MiB SDRAM + SPI1/2"
  cat > "$OUT/smoke_ctrl.resc" <<EOF
mach create "control"
machine LoadPlatformDescription @platforms/g7250_control.repl
sysbus GetRegistrationPoints sdramBank1
peripherals
quit
EOF
  CTRL_OUT="$(timeout 90 "$RN" --disable-xwt --console -e "path add @$REPO" \
        -e "include @$OUT/smoke_ctrl.resc" </dev/null 2>&1)"
  if echo "$CTRL_OUT" | grep -q "<0xC0000000, 0xC1FFFFFF>"; then
    ok "control sdramBank1 = 32 MiB (framebuffer window)"
  else
    bad "control SDRAM not narrowed to 32 MiB"
  fi
  if [ "$(echo "$CTRL_OUT" | grep -cE 'spi[12] \(STM32H7_SPI\)')" -eq 2 ]; then
    ok "control spi1 (W25Qxx) + spi2 (I2S2) registered"
  else
    bad "control expected 2 added SPI controllers"
  fi

  step "[3d] Control I2C mock overlay loads (4 DummyI2CSlave on i2c1/i2c2)"
  cat > "$OUT/smoke_ctrl_i2c.resc" <<EOF
mach create "control"
machine LoadPlatformDescription @platforms/g7250_control.repl
machine LoadPlatformDescription @platforms/g7250_control_i2c_mock.repl
peripherals
quit
EOF
  if [ "$(timeout 90 "$RN" --disable-xwt --console -e "path add @$REPO" \
        -e "include @$OUT/smoke_ctrl_i2c.resc" </dev/null 2>&1 | grep -ciE 'DummyI2CSlave')" -eq 4 ]; then
    ok "4 Control I2C mock slaves (GT911/AIC3204/PCA9557) register"
  else
    bad "expected 4 Control I2C mock slaves"
  fi

  step "[4] observe end-to-end (log capture + parse)"
  LOG="$OUT/smoke_e2e.log"; : > "$LOG"
  cat > "$OUT/smoke_e2e.resc" <<EOF
mach create "main"
machine LoadPlatformDescription @platforms/g7250_main.repl
logLevel -1 sysbus
sysbus LogAllPeripheralsAccess true
logFile @$LOG
sysbus ReadDoubleWord 0x58024400
sysbus WriteDoubleWord 0x58024400 0x1
sysbus ReadDoubleWord 0x58024800
quit
EOF
  timeout 90 "$RN" --disable-xwt --console -e "path add @$REPO" \
        -e "include @$OUT/smoke_e2e.resc" </dev/null >/dev/null 2>&1
  if python3 harness/g7250emu/observe.py "$LOG" 2>/dev/null | grep -q "^| rcc |"; then
    ok "observe parsed rcc accesses from real log"
  else
    bad "observe did not parse the captured log"
  fi
fi

step "[5] m1_run.py refuses an absent image-map (exit 2)"
( G7250_IMAGE_MAP="$OUT/no_such_image_map_dir" python3 harness/g7250emu/m1_run.py >/dev/null 2>&1 )
[ $? -eq 2 ] && ok "clean refusal" || bad "expected exit 2"

# the runner refuses a used run folder: the smoke runs' own folders of the last regression go first
for d in .private/product-runs/smoke-*; do [ -d "$d" ] && rm -rf "$d"; done

step "[6] bench self-tests on the generic models (firmware-tests/bench, product_run --selftest)"
if command -v arm-none-eabi-gcc >/dev/null 2>&1 && [ -x "$RN" ]; then
  make -s -C firmware-tests/bench >/dev/null 2>&1 || bad "bench build"
  for prog in smoke dma_test usart_test adc_test mdma_test fpga_test wdt_test spi6dma_test spi6time_test dbgmcu_test pwr_test pwr_bad_test wfewake_test tim6_test; do
    timed=0; [ "$prog" = spi6time_test ] && timed=1     # SPI6 timing is off by default (product runs)
    if G7250_SPI6_TIMED=$timed python3 harness/g7250emu/product_run.py ".private/bench/$prog.elf" firmware-tests/bench/tests-bench.json \
         --selftest --run-id "smoke-$prog" --host-timeout 180 >/dev/null 2>&1; then
      ok "bench $prog: all self-tests pass"
    else
      bad "bench $prog (see .private/product-runs/smoke-$prog/result.json)"
    fi
  done
else
  echo "  skip (no arm-none-eabi-gcc or Renode)"
fi

step "[7] product runner self-check (g7250-testlist, network bridge, fixtures; stand-in bench)"
if command -v arm-none-eabi-gcc >/dev/null 2>&1 && [ -x "$RN" ]; then
  # the row load gate (2027-01-02): with the step gate set, each row of the self-check waits under the same value, its
  # wait lines to this output (descriptor 3)
  if G7250_ROW_LOAD_GATE="$STEP_GATE" G7250_ROW_LOAD_GATE_FD=3 G7250_LOG_RING=0x2401E700 G7250_NO_FIXED_PORTS=1 G7250_TESTBENCH="$REPO/tests/fakebench" python3 harness/g7250emu/product_run.py .private/bench/net_test.elf \
       tests/fakebench/runner-selfcheck.json --run-id smoke-runner 3>&1 >/dev/null 2>&1; then
    ok "runner self-check: all pass (host-only and missing-fixture tests skip)"
    python3 tests/baseline/conflict_record_check.py > "$CL" 2>&1 && ok "ip.conflict raises in the fixture log (t_us, already_set)" || { bad "ip.conflict raises in the fixture log"; keep; }
    python3 tests/baseline/sock_read_check.py > "$CL" 2>&1 && ok "sock.log reads in the fixture log (whole answers, WRITE and OPEN entries)" || { bad "sock.log reads in the fixture log"; keep; }
  else
    bad "runner self-check (see .private/product-runs/smoke-runner/result.json)"
  fi
else
  echo "  skip (no arm-none-eabi-gcc or Renode)"
fi

step "[8] clock model: TIM2 and SysTick periods in emulated time (own clock_test)"
if command -v arm-none-eabi-gcc >/dev/null 2>&1 && [ -x "$RN" ]; then
  if G7250_NO_FIXED_PORTS=1 G7250_TESTBENCH="$REPO/tests/fakebench" python3 harness/g7250emu/product_run.py .private/bench/clock_test.elf \
       tests/fakebench/clock.json --run-id smoke-clock --no-address >/dev/null 2>&1; then
    ok "clock check: TIM2 and SysTick 50 ms periods in emulated time"
  else
    bad "clock check (see .private/product-runs/smoke-clock/result.json)"
  fi
else
  echo "  skip (no arm-none-eabi-gcc or Renode)"
fi

step "[9] own timers: no step back, no early interrupt entry, no loss by register writes (own timmono_test)"
if command -v arm-none-eabi-gcc >/dev/null 2>&1 && [ -x "$RN" ]; then
  if G7250_NO_FIXED_PORTS=1 G7250_TESTBENCH="$REPO/tests/fakebench" python3 harness/g7250emu/product_run.py .private/bench/timmono_test.elf \
       tests/fakebench/timmono.json --run-id smoke-timmono --no-address >/dev/null 2>&1; then
    ok "timer check: TIM12 and the time built from it over the whole run"
  else
    bad "timer check (see .private/product-runs/smoke-timmono/result.json)"
  fi
else
  echo "  skip (no arm-none-eabi-gcc or Renode)"
fi

step "[10] ECC crash reproducer: T-EMU-22, -23, -25 in that order in one emulator (killed the emulator with 5960f2a, 2 of 2 runs)"
if command -v arm-none-eabi-gcc >/dev/null 2>&1 && [ -x "$RN" ]; then
  if G7250_NO_FIXED_PORTS=1 G7250_TESTBENCH="$REPO/tests/fakebench" python3 harness/g7250emu/product_run.py .private/bench/net_test.elf \
       tests/fakebench/ecc-crash.json --run-id smoke-ecc-crash >/dev/null 2>&1; then
    ok "ECC crash reproducer: the emulator lives and the three tests pass"
  else
    bad "ECC crash reproducer (see .private/product-runs/smoke-ecc-crash/result.json)"
  fi
else
  echo "  skip (no arm-none-eabi-gcc or Renode)"
fi

step "[11] the state at a cut is the state at that instant, the runner slow after it (T-EMU-28)"
if command -v arm-none-eabi-gcc >/dev/null 2>&1 && [ -x "$RN" ]; then
  if G7250_TEST_CUT_DELAY_S=3 G7250_NO_FIXED_PORTS=1 G7250_TESTBENCH="$REPO/tests/fakebench" python3 harness/g7250emu/product_run.py .private/bench/net_test.elf \
       tests/fakebench/cut-freeze.json --run-id smoke-cut >/dev/null 2>&1 \
     && python3 harness/g7250emu/flash_dump_check.py .private/product-runs/smoke-cut list | grep -q "^list: dumps equal the log" \
     && python3 tests/fakebench/dump_log_check.py .private/product-runs/smoke-cut/list >/dev/null \
     && python3 tests/fakebench/cycle_wait_check.py .private/product-runs/smoke-cut/list >/dev/null; then
    ok "cut freeze: T-EMU-28 passes, the dumps agree with the recorded fractions, every flash.dump call is in the fixture log, every wait for a power cycle ended"
  else
    bad "cut freeze (see .private/product-runs/smoke-cut/result.json)"
  fi
else
  echo "  skip (no arm-none-eabi-gcc or Renode)"
fi

step "[11b] the cpu.fault stub memory only for a test that needs cpu.fault (no emulator)"
python3 tests/baseline/fault_stub_check.py > "$CL" 2>&1 && ok fault_stub || { bad fault_stub; keep; }

step "[12] cpu.fault: an undefined instruction at a chosen emulated time, thread mode, a handler, UsageFault (T-EMU-29); a handler with FAULTMASK set, lockup (T-EMU-35)"
if command -v arm-none-eabi-gcc >/dev/null 2>&1 && [ -x "$RN" ]; then
  if G7250_NO_FIXED_PORTS=1 G7250_TESTBENCH="$REPO/tests/fakebench" python3 harness/g7250emu/product_run.py .private/bench/net_test.elf \
       tests/fakebench/cpu-fault.json --run-id smoke-cpu-fault >/dev/null 2>&1; then
    ok "cpu.fault: T-EMU-29 and T-EMU-35 pass (the record and the image's own handler agree; a fault in a handler with FAULTMASK set is a lockup)"
  else
    bad "cpu.fault (see .private/product-runs/smoke-cpu-fault/result.json)"
  fi
else
  echo "  skip (no arm-none-eabi-gcc or Renode)"
fi

step "[13] diagnostic flash read log: reads, SR1, CCR1 and CR1 in emulated time (T-EMU-30)"
if command -v arm-none-eabi-gcc >/dev/null 2>&1 && [ -x "$RN" ]; then
  if G7250_FLASH_READLOG=0x080E0000-0x080E0FFF G7250_FLASH_READLOG_BOOTS=1-2 G7250_NO_FIXED_PORTS=1 G7250_TESTBENCH="$REPO/tests/fakebench" \
       python3 harness/g7250emu/product_run.py .private/bench/net_test.elf \
       tests/fakebench/flash-readlog.json --run-id smoke-readlog >/dev/null 2>&1; then
    ok "flash read log: T-EMU-30 passes (each value as the image got it)"
  else
    bad "flash read log (see .private/product-runs/smoke-readlog/result.json)"
  fi
else
  echo "  skip (no arm-none-eabi-gcc or Renode)"
fi

step "[14] power.cut at_power_on: a cut after the next power-on, used once; the fixture log names the boot it fired in (T-EMU-31)"
if command -v arm-none-eabi-gcc >/dev/null 2>&1 && [ -x "$RN" ]; then
  if G7250_NO_FIXED_PORTS=1 G7250_TESTBENCH="$REPO/tests/fakebench" python3 harness/g7250emu/product_run.py .private/bench/net_test.elf \
       tests/fakebench/cut-at-power-on.json --run-id smoke-cut-pon >/dev/null 2>&1 \
     && python3 tests/fakebench/cut_pon_check.py .private/product-runs/smoke-cut-pon/list >/dev/null \
     && python3 harness/g7250emu/flash_dump_check.py .private/product-runs/smoke-cut-pon list | grep -q "^list: dumps equal the log"; then
    ok "at_power_on: T-EMU-31 passes, the fixture log has each cut's outcome and boot, the dumps agree"
  else
    bad "at_power_on (see .private/product-runs/smoke-cut-pon/result.json, cut_pon_check.py)"
  fi
else
  echo "  skip (no arm-none-eabi-gcc or Renode)"
fi

step "[15] one fault stays one fault: T-EMU-22 raised inside its ch394.silent stretch, T-EMU-23 raised with an erase fault armed; their undos run; T-EMU-39 finds no fault armed"
if command -v arm-none-eabi-gcc >/dev/null 2>&1 && [ -x "$RN" ]; then
  G7250_FAKEBENCH_RAISE=T-EMU-22:silent,T-EMU-23:erase-fault G7250_NO_FIXED_PORTS=1 G7250_TESTBENCH="$REPO/tests/fakebench" python3 harness/g7250emu/product_run.py \
       .private/bench/net_test.elf tests/fakebench/undo-raise.json --run-id smoke-undo >/dev/null 2>&1
  if python3 tests/fakebench/undo_raise_check.py .private/product-runs/smoke-undo/result.json >/dev/null; then
    ok "undo: T-EMU-22 and T-EMU-23 one error each, their silent boot and armed fault undone, T-EMU-39 passes"
  else
    bad "undo (see .private/product-runs/smoke-undo/result.json, undo_raise_check.py)"
  fi
else
  echo "  skip (no arm-none-eabi-gcc or Renode)"
fi

step "[16] the restart after a cut, ten times: case 2 of T-EMU-28 (T-EMU-42); a bench request during the runner's power cycle waits for it, bounded and logged (calibA, 2026-11-28)"
if command -v arm-none-eabi-gcc >/dev/null 2>&1 && [ -x "$RN" ]; then
  if G7250_TEST_CUT_DELAY_S=3 G7250_NO_FIXED_PORTS=1 G7250_TESTBENCH="$REPO/tests/fakebench" python3 harness/g7250emu/product_run.py .private/bench/net_test.elf \
       tests/fakebench/cut-restart.json --run-id smoke-restart >/dev/null 2>&1 \
     && python3 tests/fakebench/cycle_wait_check.py .private/product-runs/smoke-restart/list >/dev/null \
     && python3 harness/g7250emu/flash_dump_check.py .private/product-runs/smoke-restart list | grep -q "^list: dumps equal the log"; then
    ok "restart race: T-EMU-42 passes 10 of 10, every wait for a power cycle ended, no dump 'not ready', the dumps agree"
  else
    bad "restart race (see .private/product-runs/smoke-restart/result.json, cycle_wait_check.py)"
  fi
else
  echo "  skip (no arm-none-eabi-gcc or Renode)"
fi

step "[17] the flash layer's host cost per programmed word: a scattered order, then in order (T-EMU-67)"
if command -v arm-none-eabi-gcc >/dev/null 2>&1 && [ -x "$RN" ]; then
  if G7250_NO_FIXED_PORTS=1 G7250_TESTBENCH="$REPO/tests/fakebench" python3 harness/g7250emu/product_run.py .private/bench/net_test.elf \
       tests/fakebench/flash-hostcost.json --run-id smoke-flashcost >/dev/null 2>&1 \
     && python3 tests/fakebench/flash_cost_check.py .private/product-runs/smoke-flashcost/list; then
    ok "flash host cost: T-EMU-67 passes; 2 bank, 63 sector and 63 next words, their host us per word above"
  else
    bad "flash host cost (see .private/product-runs/smoke-flashcost/result.json, flash_cost_check.py)"
  fi
else
  echo "  skip (no arm-none-eabi-gcc or Renode)"
fi

step "[18] insn.count, diagnostics only: skipped without G7250_INSN_LOG, offered and sampled with it (T-EMU-68)"
if command -v arm-none-eabi-gcc >/dev/null 2>&1 && [ -x "$RN" ]; then
  IL="$REPO/.private/product-runs/smoke-insn.log"; rm -f "$IL"
  if (unset G7250_INSN_LOG; G7250_NO_FIXED_PORTS=1 G7250_TESTBENCH="$REPO/tests/fakebench" python3 harness/g7250emu/product_run.py \
        .private/bench/net_test.elf tests/fakebench/insn-count.json --run-id smoke-insn-off >/dev/null 2>&1) \
     && G7250_INSN_LOG="$IL" G7250_NO_FIXED_PORTS=1 G7250_TESTBENCH="$REPO/tests/fakebench" python3 harness/g7250emu/product_run.py \
        .private/bench/net_test.elf tests/fakebench/insn-count.json --run-id smoke-insn >/dev/null 2>&1 \
     && python3 tests/fakebench/insn_check.py .private/product-runs/smoke-insn "$IL" .private/product-runs/smoke-insn-off; then
    ok "insn.count: T-EMU-68 skips without the variable, passes with it; the agent's samples in the log"
  else
    bad "insn.count (see .private/product-runs/smoke-insn*/result.json, insn_check.py)"
  fi
else
  echo "  skip (no arm-none-eabi-gcc or Renode)"
fi

echo
[ "$step_open" = 1 ] && printf '  load at end %s %s\n' "$(date +%H:%M:%S)" "$(_load)"
[ $fail -eq 0 ] && { echo "M1 smoke: ALL PASS"; exit 0; } || { echo "M1 smoke: FAILURES"; exit 1; }
