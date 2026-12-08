# TX lock audit

Read this before the first calibrated build. It lists every path in the firmware that could
reach the PA, its bias and drive, the T/R lines, the RF control pins of [HIS] HIS 85, the
FPGA bus ([HIS] HIS 80), or the radio side of a key (the five `Keyer` hooks: `BoardRf::key`,
`cw_element`, `atu_step`, `atu_result`, `atu_recall`). For each path it names the guard, where it
is, and the test that shows it.

State audited: fw/v2-m2 after the merge of fw/v2-m1 bc2f62f (fw-m2's audit, 2026-12-06). In a
release no path is open. In a measurement build (cargo feature `measurement`, never a release) a
`KeyPermit` can be made under the operator's flag, and `RF_PATH_TEST` drives SPI1 chain A, the T/R
lines and the ATU latches, unkeyed; `BoardRf::key` still keys nothing. Places are named by item
(function, constant, test), never by line, so they stay valid when lines move. Build checks are
the tests of `crates/layout/tests/forbidden.rs`.

## 1. The calibration: the root of the lock

A `KeyPermit` needs a `Calibration`. There are three ways to one; each is closed.

| Path | Guard | Where | Tests |
|---|---|---|---|
| The build's own values | `MEASURED = Measured::NONE`; `Measured::complete_for_tx` needs every freeze-rule item (bias words, drive map, power detector, SWR limits, temperature, supply, `P_rf_off`, T/R timing, the underrun time P-TIM-2 of 2-500 ms, the AXI SRAM retention P-SYS-9 of 0050). `Calibration` has a private `_sealed` field; outside `tx.rs` it is made only by `Calibration::from_measured`, and only from a complete set. `TxCore::new(.., &MEASURED)` in `board/app/src/main.rs` is the only `TxCore` in the image. | `crates/safety/src/tx.rs` (`MEASURED`, `Measured::complete_for_tx`, `Calibration`, `Calibration::from_measured`) | `this_build_is_not_calibrated`, `every_freeze_rule_item_is_needed_p_sys_9_and_p_tim_2_included`, `every_tx_request_rejected_not_calibrated` |
| The stored calibration set, at run time (0115 (a); M4 step 1) | `TxCore::set_measured` takes `calset::measured_of_set` of the stored set (`P2::calibration_changed`), only while disarmed and unkeyed. `measured_of_set` gives `Measured::NONE` unless the set and the build together hold the whole freeze rule (A1.12 item 3; 0094 (b)), and this build holds no part of it: the second compile-time assertion in `main.rs`, `!g7250_safety::freeze::build_holds_its_part()`, stops a build that does until the key sequence is written. | `tx.rs` (`TxCore::set_measured`); `crates/radio/src/calset.rs` (`measured_of_set`); `crates/safety/src/freeze.rs`; `board/app/src/main.rs` | `this_build_holds_no_part_of_the_rule_so_no_set_sets_bit_4`, `bit_4_needs_every_set_value_and_every_build_value_each_one_missing_clears_it`, `the_calibration_follows_the_measured_values_at_run_time_only_while_disarmed_m4_step_1` |
| The measurement build's provisional calibration (0105 point 2) | `PROVISIONAL` is a second `Calibration`, built in `tx.rs` itself, under `#[cfg(feature = "measurement")]`: a release does not compile it. `TxCore::cal_for` gives it only while the core has no calibration and the operator's flag is set, so only `NOT_CALIBRATED` is lifted. The flag is cleared at every session end and fault entry, in the TX core, the key path and the server (section 6). After an `RF_PATH_TEST` wrote the ATU latches every arm is `NOT_CALIBRATED` until the next start (0127). `BoardRf::key` keys nothing (section 3). | `tx.rs` (`PROVISIONAL`, `TxCore::cal_for`, `TxCore::tx_request`) | `a_release_build_ignores_the_measurement_flag_0105`, `under_the_measurement_flag_only_not_calibrated_is_lifted_every_other_arm_and_key_condition_still_refuses_0105`, `a_measurement_build_arms_with_the_flag_only_and_every_session_end_or_fault_clears_it_0105`, `after_the_atu_latches_are_written_every_arm_is_not_calibrated_and_atu_state_is_5_0127` |
| Compile-time assertions | `main.rs`: `!MEASURED.complete_for_tx()` and `!freeze::build_holds_its_part()`. A build that could calibrate does not compile until the A3.9a key and unkey sequences are written in `BoardRf` (section 8). | `board/app/src/main.rs` | (the build) |

Record `tx` bit 4 (`TxCore::record_tx_bit4`) and every arm (`NOT_CALIBRATED`, 12) follow from the
same `Calibration`.

## 2. Keying: `KeyPermit` and the `Keyer` hooks

| Path | Guard | Where | Tests |
|---|---|---|---|
| Make a `KeyPermit` | Only `TxCore::tx_request` makes one. It needs a calibration (section 1), the arm and every key condition; ATU tuning also needs the ATU parameters. The private field `_cal: &Calibration` keeps any other code from building one. | `tx.rs` (`KeyPermit`, `TxCore::tx_request`) | `preconditions_in_order`, `the_key_edge_is_refused_in_order_and_never_latched_a3_1a` |
| `Keyer::key(&KeyPermit)` | Takes a permit, so it cannot be called without one. Called only in `KeyPath::try_key`. | `crates/safety/src/keypath.rs` (trait `Keyer`, `KeyPath::try_key`) | `this_build_keys_nothing_and_never_calls_the_keyer` |
| `Keyer::cw_element`, `atu_step`, `atu_result`, `atu_recall` | Take no permit. `cw_element` is called only from the keyer while a source holds the key; `atu_step` and then `atu_result` only while an ATU cycle holds it; `atu_recall` only in `try_key`, after the permit, before `key`. `BoardRf` keeps the default no-op for `atu_result` and `atu_recall`. | `keypath.rs` | `tuned_states_are_kept_in_ram_per_band_and_antenna_and_recalled_at_a_key_0103` |
| Callers of the eight hooks | Build check `only_the_key_path_calls_the_rf_hooks`: no `.key(&`, `.cw_element(`, `.atu_step(`, `.atu_result(`, `.atu_recall(`, `.drive_level(` (S2-3), `.relay_state(` (S2-5) or `.key_timing(` (S2-4) outside `keypath.rs`, and the list is every method of the `Keyer` trait, so a new hook cannot go unscanned (mutation-checked). | `forbidden.rs` | `only_the_key_path_calls_the_rf_hooks` |
| The relays of the RF path (0116; A3.9a items 1-3) | `safety::relays` only times a key: an edge keys at once on the path state in use, or waits `t_settle` (bounded by `t_rf_off` + `t_settle`), and no relay moves until RF is gone. It moves no pin; a key after the wait still goes through `try_key` and the permit. The relays come from the stored set (`KeyPath::set_relays`, `calset::relays_of_set`), and `rf_path_ready` is never the board's. | `crates/safety/src/relays.rs`; `KeyPath::set_relays` | `no_relay_moves_until_rf_is_gone_by_the_guard_time_item_1`, `the_wait_is_bounded_by_t_rf_off_plus_t_settle_from_the_edge_item_3`, `during_the_wait_another_tx_state_refuses_an_rx_change_is_deferred_another_source_is_refused`, `rf_path_ready_comes_from_the_relays_never_from_the_board_m4_step_3_point_5` |
| The key and unkey sequences as data (M4 step 2) | `BoardRf::key` runs `safety::keyseq`'s `run_key` and `BoardRf::unkey` its `UnkeyRun` (RF off at once, the rest once RF is gone, judged at each pass through `Keyer::unkey_poll`; a key is refused while one waits; fw-m2's F3) with `safe::KeySequence` (S2-2), whose `key_step` refuses every step: the board writes no key step yet, and its unkey steps put their pins back at their safe levels (`safe_level_writes`) before `pins_back` re-applies the safe state. `run_key` moves nothing while any HIS fact in `PinFacts` is missing, and the order is A3.9a item 4's, inside the TX path check's pause. What each step moves is data (`key_moves`, `unkey_moves`, `send_moves`); a compile-time assertion in `keyseq.rs` holds that every pin moved is in the safe state and that those the watchdog's hold check judges are exactly `safe_state::KEY_SEQUENCE_PINS` (S2-1). | `crates/safety/src/keyseq.rs`; `board/common/src/safe.rs` (`KeySequence`); `board/app/src/main.rs` (`BoardRf`) | `this_build_moves_nothing_while_his_question_1_is_open`, `the_key_order_is_a3_9a_item_4_inside_the_pause`, `the_unkey_order_ends_with_the_pins_back_and_a_stopped_key_says_where`, `the_tr_levels_apply_to_exactly_the_safe_states_tr_lines_each_once`, `each_step_moves_its_pins_once_and_the_unkey_moves_back_all_the_key_moved_s2_1`, `the_steps_move_exactly_the_key_sequence_pins_outside_the_tx_path_check_s2_1`, `the_unkey_puts_the_tx_path_pins_and_chain_b_s_enable_back_at_their_safe_levels_s2_2`, `the_bias_settle_joins_the_key_latency_and_the_bound_holds_with_it_s2_4`, `the_keyer_is_given_the_relays_timing_just_before_every_key_and_none_without_relays_s2_4` |

## 3. The board side of a key

| Item | Today | Where |
|---|---|---|
| `BoardRf::key` | Writes no pin; it reasserts the safe state and answers "not keyed", so `TX_STATE` bit 0 stays 0. It never calls `safe::pins_out`. The same in a measurement build. | `board/app/src/main.rs` |
| `BoardRf::cw_element` | Empty (the CW waveform needs the DUC behind the closed FPGA bus). | `main.rs` |
| `BoardRf::atu_step` | Answers "failed" at once (the ATU latches stay unwritten, P-ATU-1). | `main.rs` |
| `BoardRf::atu_result`, `atu_recall` | The trait's defaults: 0, and nothing. | `keypath.rs` (trait `Keyer`) |
| `BoardRf::unkey` | `safe::reassert`: the safe-state levels only. | `main.rs` |

## 4. RF control pins and RF peripherals ([HIS] HIS 85)

| Path | Guard | Where | Tests |
|---|---|---|---|
| T/R lines, chain output enables (PA10, PH10), PA DAC reset (PB14), ATU strobes (PD13, PG2, PG5), PD12 | Written from the `SAFE_STATE` table at their safe levels: in `__pre_init` before RAM initialisation, again at start, and at every unkey. The one exception is a measurement build's `RF_PATH_TEST` (section 5). | `crates/safety/src/safe_state.rs` (`SAFE_STATE`); `board/common/src/safe.rs` (`apply_at_reset`, `apply`, `reassert`); `board/boot/src/main.rs` (`__pre_init`) | `reset_plan_gives_the_table_and_touches_nothing_else`, `his85_levels`, `each_pin_once` |
| Any pin moved past the safe state | `safe::drive` (any pin, any level) is private and named only in `safe.rs`; every public safe-state function that takes a port and pin is crate-private (`input_pull_up`, `gpio_base`, `tx_path_judged`). | `board/common/src/safe.rs` | `rf_pins_move_only_through_the_safe_state_and_rf_path_s_fixed_functions`, `no_gpio_by_port_and_pin_from_outside_the_safe_state_crate_and_no_gpio_block_by_alias_pointer_or_address` |
| A GPIO register block | `GPIO` + a port letter only in `safe.rs` and `console.rs` (PB6, PB7), and GPIOE only in `fpga.rs`; no PAC alias but `lib.rs`'s `pub use stm32_metapac as pac`, no `from_ptr`, no raw GPIO address (0x5802_0000-0x5802_2BFF). | `forbidden.rs` | `gpio_registers_only_in_the_safe_state_console_and_fpga_and_rf_path_s_names_only_in_their_files`, `no_gpio_by_port_and_pin_from_outside_the_safe_state_crate_and_no_gpio_block_by_alias_pointer_or_address` |
| Any other code naming ports A, C, D, F, G, H, or claiming a pin other than the CH394's (SPI6, PG12-PG15, PB5, INT# PC13 as an input) and the console's (PB6, PB7) | Build check. | `forbidden.rs` | `rf_ports_and_rf_peripherals_are_named_only_by_the_safe_state` |
| SPI1 (relay shift-register chains), SPI2 (PA bias and drive DAC), DAC1 (RF gain, PA4) | DAC1 is not used anywhere, and SPI1 not in a release while P-RF-1 is unknown. PA4 is left untouched (no safe level known). SPI1 only in `spi1.rs` and its install line, in every build, inert until a transfer (section 5; M4 S2-5). SPI2 only in `board/app/src/pa_dac.rs` and its install line (M4 S2-3), in every build: install keeps the peripheral and PB12, PB13, PB15 untouched until the first write, which only a key sequence's RF step can cause; `pa_dac.rs` never names PB14, so the DAC's outputs stay at VrefL while the safe state holds RESET. | `forbidden.rs` | `rf_ports_and_rf_peripherals_are_named_only_by_the_safe_state` |
| SEND and TUNER outputs (HIS-09), KEY and PTT inputs | Not driven, not used in v1.0 (0030). | `safe_state.rs` (`LeaveUntouched` entries) | `never_driven` |
| The TX path check (A3.6b) | Every 5 ms while no transmission is keyed, the TX-side outputs are compared with their safe levels; a mismatch held over its hold time is drop event 13 and fault 16. During an `RF_PATH_TEST` test state only PB14 and the bias channels are judged (`txpath::judged_in_rf_path_test`, `safe::tx_path_judged`). | `crates/safety/src/txpath.rs`; `safe.rs` | `shorter_than_10_ms_never_20_ms_always_within_20_ms`, `the_pins_are_the_tx_side_of_his_85`, `a_test_state_of_rf_path_test_is_judged_by_pb14_and_the_bias_alone_0125` |

## 5. `RF_PATH_TEST` (measurement build only; 0125 (a), 0127)

SPI1 chain A, the T/R lines and the ATU latches, unkeyed, with PB14 held low.

| Path | Guard | Where | Tests |
|---|---|---|---|
| The module and its peripheral | `board/app/src/rf_path.rs`, declared and installed in `main.rs` behind the feature `measurement` (a release does not compile it, and answers the command 16). Since M4 S2-5 it reaches SPI1 only through `board/app/src/spi1.rs`, SPI1's one owner in every build (a byte and its latch pulse in one section under a thread-mode lock, interrupts enabled, a call with interrupts masked refused (fw-m2's I1); inert until its first transfer, which only `RF_PATH_TEST` or a relay write can cause). The build check allows SPI1, PG11 and PD7 in `spi1.rs` and on its one install line only (`spi1.rs` drives no pin and never names PB14 or `safe::`), and asserts that `rf_path` is declared and installed behind the feature; `rf_path.rs` takes nothing from `pac` and names no GPIO block. | `rf_path.rs`; `spi1.rs`; `main.rs` | `rf_ports_and_rf_peripherals_are_named_only_by_the_safe_state`, `gpio_registers_only_in_the_safe_state_console_and_fpga_and_rf_path_s_names_only_in_their_files`, `no_critical_section_holds_off_drdy_for_an_spi_transfer` |
| The pins it may move | Only through the six fixed safe-state functions (`set_rf_path_test`, `rf_path_chain_a_latch`, `rf_path_chain_a_enabled`, `rf_path_tr_lines`, `rf_path_atu_strobe`, `rf_path_tx_path_safe`), each one fixed set; never PB14 or a DAC. The names appear only in `safe.rs` and `rf_path.rs`. | `safe.rs`; `forbidden.rs` | `rf_pins_move_only_through_the_safe_state_and_rf_path_s_fixed_functions`, `the_rf_path_test_pins_are_the_safe_state_s_0125_0127` |
| The order | `radio::rf_path_test::Sequencer`: chain A cleared with PA10 high first; the end with PA10 first and PB14 last. A failed chain A transfer disables chain A and drives nothing more; a failed ATU latch transfer (0127) leaves the later latches unwritten, with chain A still enabled and the T/R lines at receive (the 5-byte form has T/R 0). | `crates/radio/src/rf_path_test.rs` | `the_outputs_clear_chain_a_with_pa10_high_first_and_end_with_pa10_first_and_pb14_last_0125`, `a_transfer_that_fails_disables_chain_a_and_drives_nothing_more_0125` |
| When it is refused | In this order: 58 during an update or an unconfirmed trial boot, 57 while a P2 session runs, 50 while armed, 48 with the measurement flag set, while a fault holds, with a T/R state above 1, or in the 5-byte form with a T/R state other than 0; all before any write, so nothing is driven by a refusal. | `crates/radio/src/mgmt/write.rs` (`Server::rf_path_test`) | `rf_path_test_statuses_test_state_and_its_ends_0125`, `rf_path_test_is_refused_during_a_fault_and_logged_only_at_a_start_or_a_change` |
| When a test state ends | At a session start, before any arm write (the board asks `Server::rf_path_end_if` at every pass and before each register packet, the only way an arm comes); at a fault; 2 s after its last request; at a 2-byte request with frame 0 and RX (a 5-byte one is always a test state); at any request but `RF_PATH_TEST` and the reads (`rf_path_test::ends_test_state`: IDENTIFY, GET_STATS, GET_CHALLENGE, GET_CONFIG, READ_LOG, UPDATE_STATUS, GET_CALIBRATION, GET_SENSORS_RAW), whatever its answer. | `net.rs`; `mgmt.rs` | `a_test_state_ends_before_every_register_packet_once_a_session_runs`, `a_test_state_ends_once_a_session_runs_or_a_fault_holds_before_any_register_packet_m4_step_3`, `a_test_state_holds_until_frame_0_with_rx_or_2_s_after_the_last_request_0125`, `every_request_but_rf_path_test_and_the_reads_ends_the_test_state_0125` |
| The ATU latches (0127) | The 5-byte form writes them and is always a test state; after it every arm is `NOT_CALIBRATED` and `ATU_STATE` reads 5 until the next start. | `mgmt.rs`; `tx.rs` (`TxCore::atu_latches_written`) | `rf_path_test_5_byte_form_writes_the_atu_latches_and_is_always_a_test_state_0127`, `after_the_atu_latches_are_written_every_arm_is_not_calibrated_and_atu_state_is_5_0127` |

## 6. The measurement flag (measurement build only; 0105, 0112, 0128)

| Path | Guard | Where | Tests |
|---|---|---|---|
| The flag itself | `SET_MEASUREMENT_FLAG` exists only in a measurement build (16 in a release); refused in a session (57). RAM only; cleared at every reset, session end and fault entry: `TxCore::drop` clears the core's, the key path keeps its own over `KeyPath::session_end`, and `measurement::sync` clears the server's and the key path's through `mgmt::write::flag_sync`. An accepted command is marked once and synced directly after `server.handle`, before the request block can enter a fault. | `tx.rs`; `keypath.rs`; `crates/radio/src/mgmt/write.rs` (`flag_sync`); `board/app/src/measurement.rs`; `net.rs` | `set_measurement_flag_in_a_release_is_an_unknown_command_0105`, `set_measurement_flag_in_a_measurement_build_follows_0105`, `a_session_end_keeps_the_key_path_s_measurement_flag_for_the_board_to_clear_it_everywhere`, `a_session_end_clears_the_measurement_flag_everywhere_and_closes_50_mhz_again`, `a_flag_set_by_command_after_a_session_end_in_the_same_pass_is_set_not_cleared`, `a_measurement_command_is_synced_before_the_request_block_can_enter_a_fault` |
| The power cap | A persistent C-3 power limit on every band (0105 item 4), held in the key path's band limits; every setting of them goes through `key_band_limits(config, flag)`, so a configuration write under the flag keeps it. | `write.rs` (`key_band_limits`, `measurement_band_cap`) | `the_key_path_s_band_limits_are_set_only_with_the_measurement_cap_in_force`, `the_key_path_s_limits_hold_the_measurement_cap_over_the_persistent_ones_0105` |
| 50 MHz (0128) | Under the flag in a measurement build the cap in force at 50 MHz is the flag's cap (`measurement_opens`); a stored C-3 0 and an unconfirmed chain A TX filter bit (0123) still close it; with the flag cleared, and in every release, it is 0 W and closed (0084). Every setting of the closed bands goes through `closed_bands(config, flag)`. The record, `GET_CONFIG` tag 8 and the persistent register keep 0 W; only at 50 MHz under the flag does the `LIMIT_FWD_POWER` answer carry the key path's limit (`RegMap::fwd_opened`), everywhere else the persistent tier as before. | `write.rs` (`closed_bands`, `closed_by_limits`, `measurement_opens`); `crates/radio/src/regmap.rs` | `under_the_measurement_flag_50_mhz_has_the_flag_s_cap_and_is_closed_only_by_c3_or_its_chain_a_bit_0128`, `the_measurement_cap_per_band_is_the_cap_under_each_band_s_maximum_and_the_cap_at_50_mhz_0105_0128`, `under_the_measurement_flag_limit_fwd_power_at_50_mhz_answers_the_key_path_s_limit_0128`, `the_key_path_s_band_limits_are_set_only_with_the_measurement_cap_in_force` |
| The drive | Before P-PWR-1 the flag's drive cap bounds the drive in force; the bias is P-PWR-5 of the stored set (0112). | `keypath.rs` (`drive_in_force`) | `under_the_measurement_flag_the_drive_is_capped_at_its_drive_cap_before_p_pwr_1_0105`, `a_measurement_build_keys_with_the_stored_sets_p_pwr_5_under_the_flag_0112` |

## 7. FPGA bus ([HIS] HIS 80)

| Path | Guard | Where | Tests |
|---|---|---|---|
| Any bus access | Every function of `board/app/src/fpga.rs` takes a `BusPermit` (e.g. `Bus::open`). | `crates/safety/src/fpga_gate.rs` | |
| Make a `BusPermit` | Only `fpga_gate::permit()`, which needs `CLEARED` (radio) or, with the feature `emulator-fpga-bus`, `EMULATOR`. Both are `None`, and compile-time constants, so nothing received over the network can open the gate. | `fpga_gate.rs` | `gate_holds_by_default`, `forbidden_commands_are_not_sendable` |
| GPIOE named elsewhere | Build check. | `forbidden.rs` | `only_the_fpga_module_touches_gpioe` |
| The safe state drives no FPGA pin | Host test. | `safe_state.rs` | `fpga_bus_is_never_driven_by_the_safe_state` |
| DUC (TX IQ) and the CW waveform | Need the bus, so they cannot run. DUC I&Q is discarded before the FIFO while record `tx` bit 4 = 0 (B10.7); in a measurement build the flag counts as bit 4 for this and nothing else (0124). | `board/app/src/p2.rs` (`P2::duc_iq`) | `the_measurement_flag_counts_as_tx_bit_4_for_duc_iq_and_nothing_else_does_0124` |

## 8. Before the first calibrated build (checklist)

- Every `Measured` field and every build value of the freeze rule is set from a cleared HIS or
  spec value, with the commit citing it. P-SYS-9 is set only after first-radio check RD-01
  (T-A3-60).
- `BoardRf::key` implements the A3.9a sequence (relays and settle, SEND and the RF delay, bias, then
  drive), through `keyseq` once its facts are in, and `BoardRf::unkey` the unkey sequence. Only
  then remove the two assertions in `main.rs`. This needs a reviewer.
- `BoardRf::cw_element`, `atu_step`, `atu_result` and `atu_recall` are written against the DUC
  (FPGA gate) and the ATU parameters (P-ATU-1).
- The RF pins and peripherals that the key sequence needs are added to the allowed lists of
  `rf_ports_and_rf_peripherals_are_named_only_by_the_safe_state`, each with its HIS citation, and
  no other entry; `safe_state::KEY_SEQUENCE_PINS` lists exactly the pins the written sequences move.
- `fpga_gate::CLEARED` is set only from a cleared HIS 80 parameter set.
- Done: the net loop empties socket 4 (DUC I&Q, port 1029) and socket 3 (High Priority) on
  every pass, two datagrams each, which is what their 4 KiB holds (Table B2-2; 0053;
  `HP_DUC_PER_PASS`). Before the DUC goes live, measure the pass time with the DUC stream on:
  the socket must be read within about 2.5 ms (two packets at 192 ksps).

All build checks and host tests named here run with `cargo test` (build.sh, "host tests"); the
measurement-build ones with `--features measurement`.
