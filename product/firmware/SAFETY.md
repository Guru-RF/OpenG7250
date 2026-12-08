# Safety case of the G7250 main firmware, r1.0

For each hazard: the rule that guards it, where the code is, the spec section, and the tests that
show it. Tests are named by their function (host tests, `cargo test`) or their id (bench tests on
the emulator, `testbench/`; results in spec's `analysis/m3-evidence.md`). **Radio** marks what only
the radio can show. The code map is `ARCHITECTURE.md`.

Standing state of r1.0 as built:
- **TX is locked.** In a release no `KeyPermit` can exist: `tx::MEASURED` is not complete, and a
  stored calibration set cannot complete the calibration either (below). Every arm is answered
  `NOT_CALIBRATED` and record `tx` bit 4 reads 0. `BoardRf::key` keys nothing, and two
  compile-time assertions (`!MEASURED.complete_for_tx()`, `!freeze::build_holds_its_part()`) stop a
  build that could calibrate until the A3.9a key sequence is written (`board/app/src/main.rs`).
  Host tests: `this_build_is_not_calibrated`, `every_tx_request_rejected_not_calibrated`,
  `this_build_keys_nothing_and_never_calls_the_keyer`. The paths and their guards are in
  `docs/tx-lock-audit.md`.
- **The limit thresholds are pending** (Annex P). No row of Table A3-2 acts in this build
  (`pending_thresholds_never_act`, `with_every_threshold_pending_no_row_ever_acts`,
  `wired_limits_with_pending_thresholds_never_act`).
- **The decisions 0001-0128 are in** (0084-0121 accepted by ON8ST on 2026-12-05, 0122-0128 on
  2026-12-06). The run-time TX path of 0115 (a) is built (M4 step 1): `TxCore::set_measured` takes
  the stored set, only while disarmed and unkeyed. Under 0094 (b) the build holds no part of the
  freeze rule yet, so no stored set can complete the calibration
  (`this_build_holds_no_part_of_the_rule_so_no_set_sets_bit_4`,
  `bit_4_needs_every_set_value_and_every_build_value_each_one_missing_clears_it`,
  `the_calibration_follows_the_measured_values_at_run_time_only_while_disarmed_m4_step_1`).
- **A measurement build** (0105, 0112, 0125, 0127, 0128; cargo feature `measurement`) arms under
  the operator's measurement flag with the provisional limits and a 30 s TX time: under the flag
  `TxCore::tx_request` makes a `KeyPermit` from the provisional calibration (only `NOT_CALIBRATED`
  is lifted), and `BoardRf::key` keys nothing with it. It also has `RF_PATH_TEST` (H1) and the
  50 MHz step under the flag's cap (H1, H2). It is never a release: no image in `out/` sets the
  feature, a release holds none of its code and answers `SET_MEASUREMENT_FLAG` and `RF_PATH_TEST`
  with 16, and `build.sh` builds it as a check only. The flag is cleared at every reset, session end
  and fault entry, in the TX core, the key path and the server. Host tests:
  `a_release_build_ignores_the_measurement_flag_0105`,
  `set_measurement_flag_in_a_release_is_an_unknown_command_0105`,
  `under_the_measurement_flag_only_not_calibrated_is_lifted_every_other_arm_and_key_condition_still_refuses_0105`,
  `a_measurement_build_arms_with_the_flag_only_and_every_session_end_or_fault_clears_it_0105`,
  `a_session_end_keeps_the_key_path_s_measurement_flag_for_the_board_to_clear_it_everywhere`,
  `a_session_end_clears_the_measurement_flag_everywhere_and_closes_50_mhz_again`,
  `a_flag_set_by_command_after_a_session_end_in_the_same_pass_is_set_not_cleared`,
  `a_measurement_command_is_synced_before_the_request_block_can_enter_a_fault`.
- Most rules below therefore protect a transmission that cannot happen yet. Their host tests run
  them on a simulated calibrated core. On the emulator a "no SEND" result shows the lock, not the
  rule (see the review of tb's E-tests).

## H1. RF while not commanded

| Rule | Code | Spec | Host tests | Emulator | Radio |
|---|---|---|---|---|---|
| The RF control pins at their safe levels before anything else, at every start, in both images, within 20 µs of the first instruction | `safety::safe_state`, `board/common/src/safe.rs`, `__pre_init`; `board/check-safe-margin.py` (cycle bound in every ELF) | A3.6; [HIS] HIS 85; 0045 | `his85_levels`, `output_enables_before_anything_else`, `each_pin_once`, `reset_plan_gives_the_table_and_touches_nothing_else`, `never_driven`, `pd5_is_never_driven_low`, `power_hold_high_0029`, `fpga_bus_is_never_driven_by_the_safe_state` | T-A3-06 (pass) | **Radio**: the pin levels within 20 µs on a scope |
| Back to the safe state at every unkey, session end and fault | `BoardRf::unkey` (`safe::reassert`), `stop.rs` | A3.6, A3.6a | `calibrated_arm_key_and_drop_order`, `a_host_disarm_and_a_session_end_while_armed_unkey_drop_and_issue_a_new_token_a3_2` | T-A3-06, T-A3-47 | |
| The TX path check: while no transmission is keyed (the arm opens nothing, 0088 (a)), the TX-side outputs are checked every 5 ms; it pauses only while keyed and while a key or unkey sequence has a pin away from its safe level; a mismatch held over its hold time is drop event 13 of Table A3-1 and fault code 16 `TX_PATH_NOT_BLOCKED` (Table B8-3); during a measurement build's `RF_PATH_TEST` test state only PB14 and the bias channels are judged (A3.6b's exception) | `safety::txpath` (`paused`, `judged_in_rf_path_test`), `tx_path` task (interrupt executor), `safe::tx_check_paused`, `safe::tx_path_judged` | A3.6b; 0066, 0088; 0125 (a) | `a_test_state_of_rf_path_test_is_judged_by_pb14_and_the_bias_alone_0125`, `shorter_than_10_ms_never_20_ms_always_within_20_ms`, `the_pins_are_the_tx_side_of_his_85`, `bias_channels_by_the_value_last_written`, `no_check_while_armed_or_keyed` (the run restarts after a pause), `the_check_pauses_through_the_unkey_tail_and_from_the_key_edge_0088`, `the_arm_opens_nothing_only_a_keyed_transmission_pauses_the_tx_path_check_0088`, `samples_during_flash_work_t_b5_22` | T-A3-61 (pass) | |
| The other safety pins checked by the watchdog task, re-applied and a class 2 fault if not held; while the TX path check is paused only the pins the key sequence moves (`KEY_SEQUENCE_PINS`) leave the check; the 250 ms interval is this firmware's choice (the spec names one only for A3.6b's TX path check) | `watchdog` task, `main.rs`; `safe_state::watchdog_checks` | A3.6 (the safe state held); A3.5; 0088 | `the_watchdog_hold_check_pauses_only_the_key_sequence_pins_while_keyed_f5` | T-A3-61 | |
| RF seen while not keyed, past `t_blank`, is fault `RF_NOT_KEYED` | `safety::limits` | Table A3-2, last row; A3.9a item 6 (`t_blank`; "RF commanded"); threshold and `t_blank` P-SEN-3 | `rf_while_not_keyed_strictly_above_the_threshold_after_t_blank_enters_rf_not_keyed`, `wired_rf_not_keyed_runs_in_a_cw_element_gap`, `wired_rf_not_keyed_runs_in_a_ptt_i_and_q_silence_longer_than_t_blank_t_a3_57` | | **Radio**: thresholds (P-SEN-3) |
| A key only on an allowed edge under a valid, confirmed arm: never a held bit, never a refused edge latched, never outside the TX ranges | `safety::tx` (`write_tx_arm`, `tx_request`), `safety::keypath` | A3.1a, B10.2; 0007 | `preconditions_in_order`, `the_key_edge_is_refused_in_order_and_never_latched_a3_1a`, `ptt_edge_keys_release_unkeys_and_a_held_bit_never_keys`, `the_ranges_follow_the_configured_region_c_6`, `tokens_never_forbidden_and_always_new` | T-A3-69 (lock evidence) | **Radio**: keying (M4) |
| A band at 0 W (its C-3 limit, or the built-in value) is outside the transmit ranges in force: no key, no tune there, and a retune into it unkeys; the bands are closed until the board sets them, and a configuration that does not decode closes every band. The one exception: in a measurement build under the flag, 50 MHz's built-in 0 W does not close it (its limit is the flag's cap, 0128); a stored C-3 0 and an unconfirmed chain A TX filter bit (0123) still close it, and with the flag cleared, and in every release, it is closed. Every setting of the closed bands passes the flag in force | `safety::keypath` (`set_closed_bands`), `radio::mgmt::write::closed_bands` (`measurement_opens`) | A3.1a; 0084; 0123; 0128 | `a_band_at_0_w_is_outside_the_transmit_ranges_0084`, `atu_tune_in_a_band_at_0_w_is_not_keyable_0084`, `under_the_measurement_flag_50_mhz_has_the_flag_s_cap_and_is_closed_only_by_c3_or_its_chain_a_bit_0128`, `a_session_end_clears_the_measurement_flag_everywhere_and_closes_50_mhz_again`, `the_key_path_s_band_limits_are_set_only_with_the_measurement_cap_in_force` | | |
| `RF_PATH_TEST` (measurement build only): SPI1 chain A, the T/R lines and the ATU latches driven unkeyed, PB14 held low, only through six fixed safe-state functions; refused, in this order and before any write, during an update or unconfirmed trial (58), in a session (57), while armed (50), and with the measurement flag set, during a fault, with a T/R state above 1 or in the 5-byte form with a T/R state other than 0 (48); the test state ends at a session's start before any arm write, at a fault, 2 s after its last request, at a 2-byte request with frame 0 and RX, and at any request but `RF_PATH_TEST` and the reads (`rf_path_test::ends_test_state`); a failed chain A transfer disables chain A and drives nothing more, a failed ATU latch transfer leaves the later latches unwritten with the T/R lines at receive; after the ATU latches are written every arm is `NOT_CALIBRATED` until the next start | `board/app/src/rf_path.rs` (feature `measurement`), `radio::rf_path_test` (`Sequencer`), `radio::mgmt`, `board/common/src/safe.rs` (`rf_path_*`); build checks in `crates/layout/tests/forbidden.rs` | 0125 (a), 0127; A3.6b; [HIS] HIS 85 | `rf_path_test_statuses_test_state_and_its_ends_0125`, `rf_path_test_is_refused_during_a_fault_and_logged_only_at_a_start_or_a_change`, `a_test_state_ends_once_a_session_runs_or_a_fault_holds_before_any_register_packet_m4_step_3`, `a_test_state_holds_until_frame_0_with_rx_or_2_s_after_the_last_request_0125`, `every_request_but_rf_path_test_and_the_reads_ends_the_test_state_0125`, `the_outputs_clear_chain_a_with_pa10_high_first_and_end_with_pa10_first_and_pb14_last_0125`, `a_transfer_that_fails_disables_chain_a_and_drives_nothing_more_0125`, `the_rf_path_test_pins_are_the_safe_state_s_0125_0127`, `rf_path_test_5_byte_form_writes_the_atu_latches_and_is_always_a_test_state_0127`, `after_the_atu_latches_are_written_every_arm_is_not_calibrated_and_atu_state_is_5_0127`; build checks `rf_ports_and_rf_peripherals_are_named_only_by_the_safe_state`, `rf_pins_move_only_through_the_safe_state_and_rf_path_s_fixed_functions`, `gpio_registers_only_in_the_safe_state_console_and_fpga_and_rf_path_s_names_only_in_their_files`, `no_gpio_by_port_and_pin_from_outside_the_safe_state_crate_and_no_gpio_block_by_alias_pointer_or_address`, `a_test_state_ends_before_every_register_packet_once_a_session_runs` | | **Radio**: the chain A and T/R levels (measurement protocols) |
| No relay of the RF path moves under RF: a key waits `t_settle` for a relay change (bounded by `t_rf_off` + `t_settle`), and nothing moves until RF is gone by the guard time; another TX state waits or is refused; the relays only time a key, which still needs the permit | `safety::relays`, `KeyPath::set_relays` | A3.9a items 1-3; 0116 | `no_relay_moves_until_rf_is_gone_by_the_guard_time_item_1`, `the_wait_is_bounded_by_t_rf_off_plus_t_settle_from_the_edge_item_3`, `a_key_on_the_state_in_use_keys_at_once_another_waits_exactly_t_settle_item_2`, `during_the_wait_another_tx_state_refuses_an_rx_change_is_deferred_another_source_is_refused`, `rf_path_ready_comes_from_the_relays_never_from_the_board_m4_step_3_point_5` | | **Radio**: P-RF-1 to P-RF-3 |
| The key and unkey sequences (A3.9a item 4) move nothing while any HIS fact is missing, and keep A3.9a's order inside the TX path check's pause; what each step moves is data, and the pins it moves that the watchdog holds are exactly `KEY_SEQUENCE_PINS`, checked at compile time; not wired into the board yet | `safety::keyseq` (`run_key`, `run_unkey`, `key_moves`, `unkey_moves`, `send_moves`, `moves_exactly_the_key_sequence_pins`) | A3.9a item 4; 0088 | `this_build_moves_nothing_while_his_question_1_is_open`, `the_key_order_is_a3_9a_item_4_inside_the_pause`, `the_unkey_order_ends_with_the_pins_back_and_a_stopped_key_says_where`, `the_tr_levels_apply_to_exactly_the_safe_states_tr_lines_each_once`, `each_step_moves_its_pins_once_and_the_unkey_moves_back_all_the_key_moved_s2_1`, `the_steps_move_exactly_the_key_sequence_pins_outside_the_tx_path_check_s2_1` | | **Radio**: keying (M4) |
| A key needs PA enable twice over: the session's General packet and the key path's own state | `KeyPath::try_key` | B10.10; A3.6a | `the_path_refuses_a_key_while_its_own_pa_enable_is_clear_whatever_the_caller_says_b10_10`, `pa_enable_is_cleared_at_a_session_end_and_a_takeover_and_the_next_owner_must_set_it_t_a3_74` | T-A3-74 (register halves) | |
| A stale or duplicated High Priority packet never makes a false edge | `safety::hp_order` | B11.6a | `numbered_duplicates_and_older_packets_are_discarded_counted_and_never_key_t_b11_10`, `unnumbered_1_0_1_within_5_ms_keys_once_and_10_ms_later_keys_again_t_b11_11`, `a_stale_release_unkeys_and_only_an_accepted_0_then_1_keys_again_t_b11_16`, `the_test_vector_of_b11_6a_t_b11_13` | T-B11-10, -11, -14 to -16 (reference model) | |
| A short C&C packet has no effect at all | `session::discard_short` (before anything acts on a packet) | B11.3 | `discard_short_counts_each_short_packet_once_and_passes_full_ones`, `ports_1024_to_1027_short_packets_change_nothing_and_a_session_still_starts_and_stops_after_any_bytes_b11_3` | T-B11-02 (reference model) | |
| Malformed input on any port: no panic, no key, no stuck state | parsers in `proto`, `radio`, `safety` | B11; A1.4 | `crates/radio/tests/fuzz_parsers.rs` (every port, 20 000 cases each, debug and release) | | |
| The FPGA bus stays closed; the forbidden commands cannot be sent; no configuration frame is written outside the A3.6 safe state, and the candidate frame only in a test build | `safety::fpga_gate` | B6.1; Annex P P-RX-2; [HIS] HIS 80 | `gate_holds_by_default`, `forbidden_commands_are_not_sendable` | | |

## H2. Over-power

| Rule | Code | Spec | Host tests | Radio |
|---|---|---|---|---|
| Forward power over *L*: REDUCE, then UNKEY if still over 200 ms later; a path with no PEP estimate is refused at the key | `safety::limits` | A3.4, A3.4c; Table A3-2 | `fwd_pep_detector_holds_pep_to_l_and_the_am_carrier_to_25_w`, `fwd_mean_only_uses_the_pep_estimate_for_every_class_and_the_class_mean_on_top`, `fwd_still_over_200_ms_after_reduce_unkeys_and_the_next_request_recovers`, `fwd_a_path_without_an_estimate_is_refused_at_the_key_not_tripped` | **Radio**: P-PWR-1/2, P-SEN-1/2; the PA's time course (T-A3-02 part) |
| The drive is capped from P-PWR-1 at every key, before RF, at the band's *L* for the mode class; a drive map whose cap could land high is refused; a tune cycle is capped at *L* | `safety::drive`, `safety::keypath` | A3.4c; 0085 | `the_drive_is_capped_at_the_key_before_rf_0085`, `the_cap_keeps_l_for_every_class_and_the_am_bounds_0085`, `a_map_whose_cap_could_land_high_is_refused`, `the_cap_takes_the_bands_own_c3_limit_0085_m1`, `a_tune_cycle_with_no_class_is_capped_at_l_0085_l4` | **Radio**: P-PWR-1 |
| One drive path for every TX source, the keyer included; REDUCE lowers the drive in force; the drive in force is the lowest of the host's drive, the key cap, the SWR or temperature cap and the reduction | `safety::keypath` (`drive_in_force`, `fold_reduce`) | A3.3; 0086 | `one_drive_path_for_every_source_the_keyer_included_0086`, `reduce_lowers_the_drive_in_force_for_every_source_0086_point_4`, `the_drive_in_force_is_the_lowest_of_all_four_bounds_at_once_f1_a`, `under_the_measurement_flag_the_drive_is_capped_at_its_drive_cap_before_p_pwr_1_0105` | |
| In a measurement build the flag's power cap is a persistent C-3 power limit on every band, the lower of the cap and the band's limit (at 50 MHz the cap itself, 0128, under any stored C-3 limit); a configuration write under the flag keeps it, since every setting of the key path's band limits passes the flag in force; `LIMIT_FWD_POWER` at 50 MHz answers that limit, while the record and `GET_CONFIG` tag 8 keep 0 W | `radio::mgmt::write` (`key_band_limits`, `measurement_band_cap`), `radio::regmap` (`fwd_power_answer`), `board/app/src/measurement.rs` | 0105 item 4; 0128; A3.4c; 0118 | `the_key_path_s_limits_hold_the_measurement_cap_over_the_persistent_ones_0105`, `the_measurement_cap_per_band_is_the_cap_under_each_band_s_maximum_and_the_cap_at_50_mhz_0105_0128`, `under_the_measurement_flag_limit_fwd_power_at_50_mhz_answers_the_key_path_s_limit_0128`, `the_key_path_s_band_limits_are_set_only_with_the_measurement_cap_in_force` | **Radio**: protocol 5 (P50, under an external meter) |
| The lowest cap of the reducing rows wins | `safety::limits` | A3.4a | `the_lowest_cap_of_the_reducing_rows_wins_and_the_status_bits_add_up`, `tx_state_bits_warn_and_reduce` | |
| A limit write looser than the persistent C-3 value is not taken; LIMIT_SWR and LIMIT_PA_TEMP read 0 until known | `radio::regmap`, `store` (C-3) | A1.6 C-3; Table B8-2 | `factory_reads_of_limit_swr_and_limit_pa_temp_are_0_not_known_t_a3_03`, the store's C-3 tests | T-A3-03 (reference model) |
| Maximum TX time and keyed timeout end a transmission | `safety::keypath` | B10.5 | `max_tx_time_unkeys_with_limit_id_7`, `keyed_timeout_not_before_and_by_plus_10_ms` | |

## H3. High SWR

| Rule | Code | Spec | Host tests | Radio |
|---|---|---|---|---|
| SWR above S1 caps power to the end of the transmission; above S2 unkeys and counts a trip; three trips in 10 s enter `SWR_REPEATED`, the third entry since power-on class 2 | `safety::limits`, `safety::fault`, `safety::counters` | A3.4, A3.4a, A3.5 | `swr_comparison_is_strict_and_exact`, `swr_above_s1_caps_and_the_cap_holds_to_the_end_of_the_transmission`, `swr_is_evaluated_only_above_p_min_strictly`, `swr_above_s2_unkeys_and_counts_a_trip`, `three_swr_unkey_trips_within_10_s_enter_swr_repeated`, `wired_swr_above_s2_unkeys_with_reason_4_and_limit_id_2_and_counts`, `the_third_entry_of_a_class_1_code_is_class_2` | **Radio**: S1, S2, P-SEN (detectors) |

## H4. PA temperature

| Rule | Code | Spec | Host tests | Radio |
|---|---|---|---|---|
| T1 warns until below T1 minus the hysteresis, T2 caps (with hysteresis), T3 unkeys with an inhibit, T4 is `PA_OVERTEMP`; one sample over T3 and T4 is one trip; a crossing while unkeyed that sets an inhibit is no trip | `safety::limits` | A3.4, A3.4a, A3.5; 0107 | `pa_temp_warn_at_t1_lifts_below_t1_minus_hysteresis_0107`, `a_threshold_crossed_while_unkeyed_that_sets_an_inhibit_is_no_trip_0107`, `t3_and_t4_in_one_sample_unkey_as_the_faults_arm_drop_0107`, `pa_temp_cap_from_t2_lifts_only_below_t2_minus_hysteresis`, `pa_temp_t3_unkeys_with_an_inhibit_that_lifts_below_t3_minus_hysteresis`, `pa_temp_t4_enters_pa_overtemp_once_and_its_condition_goes_below_t4_minus_hysteresis`, `wired_inhibit_refuses_the_key_not_latched_and_t4_is_handed_to_the_fault_path_t_a3_16_t_a3_31` | **Radio**: T1-T4, the sensor filter (P-SEN-4; T-A3-12 part). This firmware's own choice, not the spec's: a sample without a reading keeps a cap in force until the reading comes back; a sensor that stays silent is `SENSOR_IMPLAUSIBLE` (H5) |

A reset clears no inhibit by itself: every inhibit is judged again from the first reading after a
start (0107 point 2; `inhibits_are_judged_again_from_the_first_reading_after_a_start_0107`). The
temperature inhibit holds at or above T3 minus the hysteresis; the supply inhibit is set above the
range and below the lower `UNKEY` value.

## H5. Supply

| Rule | Code | Spec | Host tests | Radio |
|---|---|---|---|---|
| The core supply configured once, explicitly; a mismatch or a time-out holds the MCU before the HAL | `safety::supply`, `board/common/src/supply.rs` | A3.5a; [HIS] HIS 10 | `case1_already_his10_is_not_written`, `case2_power_on_value_is_written_once_exactly`, `case3_other_configuration_is_not_written`, `power_on_value_locked_by_earlier_stage_is_a_mismatch`, `ready_wait_is_bounded`, `fault_line_a3_5a`, `app_gate` | T-A3-59 (needs `supply.sim`; skip) |
| Under-voltage while keyed reduces, then unkeys with an inhibit; while unkeyed, below the lower value the inhibit holds (no trip); over-voltage unkeys with an inhibit; current above the limit unkeys | `safety::limits` | Table A3-2; 0091, 0107 | `supply_range_edges_are_inside`, `under_voltage_while_keyed_reduces_and_below_the_lower_value_unkeys_with_inhibit`, `under_voltage_while_unkeyed_holds_the_inhibit_below_the_lower_value_0091`, `over_voltage_unkeys_with_inhibit_also_unkeyed_and_the_inhibit_lifts_after_2_s_inside`, `current_above_the_limit_unkeys_strictly` | **Radio**: the supply limits (P-SEN) |
| A sensor out of range or silent is `SENSOR_IMPLAUSIBLE`, code 9, class 2: judged at every read once record `tx` bit 4 is 1, armed or not, keyed or not; with bit 4 = 0 read and reported, never judged. Judged by time: out of range at the first reading outside the range, missing after P-SEN-2's detection time with no reading, stuck after that time unchanged where a change is expected (fwd and rev while RF is commanded, PA temperature and supply); so the detection time is P-SEN-2's own value, acted on at the first read after it. The sensors are read every read period, session or not, once bit 4 is 1, under a measurement build's flag, and once the stored set holds P-SEN-1 and P-SEN-3; otherwise on demand | `safety::limits`, `KeyPath::on_sample` | Table A3-2 "Sensor plausibility"; Table B8-3 code 9; 0090 | `a_sensor_out_of_range_enters_sensor_implausible_once`, `a_sensor_without_a_reading_for_the_detection_time_is_missing`, `sensors_are_never_judged_with_tx_bit_4_clear_and_judged_unarmed_once_set_0090` | |

## H6. A stuck key

| Rule | Code | Spec | Host tests | Emulator |
|---|---|---|---|---|
| Keyed timeout: no High Priority packet for `KEYED_TIMEOUT` unkeys, the arm is kept, and a new edge is needed | `safety::keypath` | B10.5 | `keyed_timeout_not_before_and_by_plus_10_ms`, `b11_6a_discarded_packets_have_no_effect_and_the_keyed_timeout_runs_on_t_b11_10` | T-B10-50 (M4) |
| TX IQ underrun unkeys after the underrun time | `safety::keypath` | B10.5 | `underrun_unkeys_ptt_after_the_underrun_time_bounded_by_the_keyed_timeout` | |
| CWX held past 1000 ms unkeys and blocks; the hang delay is clamped | `safety::keypath`, `safety::cw` | B10.5a, B10.5b | `cwx_cap_ends_the_cw_or_the_ptt_transmission_and_blocks`, `t_a3_51_the_hang_delay_is_clamped_to_2000_ms_and_ends_by_the_keyed_timeout` | T-A3-51 (reference model) |
| PA enable cleared and a mode class change unkey and never re-key | `safety::keypath` | B10.10, A3.9c | `pa_enable_cleared_and_mode_class_change_unkey_and_never_rekey`, `tx_mode_class_changes_only_on_an_accepted_other_value_t_a3_77` | T-A3-77 (register half) |
| An RF path change while keyed (antenna, ATU in or out, RX preamplifier) is refused, and ends a CW hang delay; the ATU is `NOT_CALIBRATED` until P-ATU-1; tuned states are kept in RAM per band and antenna and recalled at a key | `safety::keypath` | 0099, 0100, 0101, 0103 | `an_rf_path_change_is_refused_while_keyed_and_ends_a_cw_hang_delay_0099`, `atu_mode_not_calibrated_until_p_atu_1_then_in_or_out_0100`, `an_rx_preamp_change_while_keyed_is_refused_0101`, `tuned_states_are_kept_in_ram_per_band_and_antenna_and_recalled_at_a_key_0103` | |
| A retune while keyed outside the band unkeys | `safety::keypath` | A3.9 | `a_retune_while_keyed_is_followed_in_its_state_and_unkeys_otherwise_a3_9` | |

## H7. A lost host

| Rule | Code | Spec | Host tests | Emulator |
|---|---|---|---|---|
| The session watchdog (1 s, when effective) ends the session; the end drops the arm (unkey, new token) and resets the TX settings of Table A3-4 | `radio::session`, `safety::tx`, `radio::regmap` | B5.6, A3.2, A3.6a | `watchdog_1s_only_when_effective`, `a_stale_high_priority_packet_feeds_no_watchdog_stops_nothing_and_retunes_nothing_b5_6`, `a_host_disarm_and_a_session_end_while_armed_unkey_drop_and_issue_a_new_token_a3_2`, `pa_enable_is_cleared_at_a_session_end_and_a_takeover_and_the_next_owner_must_set_it_t_a3_74` | T-B5-01, -02, -10 (pass); T-A3-06, -47 |
| Link loss and a slow link: no session runs; a run request or `CAP_REQUEST` on a slow link is answered with LINK_STATUS and STREAM_STATUS, every stream byte 8 | `radio::session` (`SlowLinkAnswer`), `radio::stream` | B5.8; 0110 | `slow_link_refuses_and_link_loss_ends`, `on_a_slow_link_run_requests_and_cap_requests_share_one_answer_limit_b5_8_t_b5_12`, `on_a_slow_link_every_stream_byte_reads_8_whatever_the_run_bit_0110` | T-B5-12 |
| A stop packet stops the session and applies none of its other fields | `safety::keypath`, `radio::session` | B5.4; 0108 | `a_stop_packet_is_numbered_and_applies_none_of_its_fields_0108` | |
| A takeover drops the old owner's arm and tells it | `safety::tx` (`takeover`), `radio::session` | A2.4, B5.7 | `takeover_while_not_armed_reports_takeover_with_a_new_token_t_a2_16`, `takeover_by_any_cnc_from_another_host` | |
| Port 1027 read at least every 2 ms whatever else runs; safety timing does not depend on network load | `session::P2_PASS`, `GapMeter` | B2.3 ("High Priority bursts"); A3.10; 0054 | `the_p2_pass_reads_at_most_one_datagram_between_two_checks_of_1027`, `the_gap_meter_counts_busy_stretches_between_1027_checks_only_in_a_session` | T-A3-13 (reference model) |

## H8. A crash

| Rule | Code | Spec | Host tests | Emulator | Radio |
|---|---|---|---|---|---|
| Every fault vector and the panic path: a known stack, the safe pins, the commanded word cleared, one log line, a software reset; a second entry resets at once | `board/common/src/stop.rs`, `kept::StopGuard`, `kept::fault_kind`; `board/check-fault-vectors.py` | A3.6; 0075, 0078 | `the_stop_path_logs_on_its_first_entry_only`, `the_kind_of_a_processor_fault_line_0075` | T-A3-62 (skip: the `cpu.fault` fixture) | **Radio**: drill F3 item 5 (timing) |
| No fault can be raised where it cannot be taken: kept RAM is read only at start | `persist.rs`, `kept::Newest`; `board/check-faultmask.py` | A3.5; 0075 point 5 | `the_cached_counters_read_nothing_after_start_and_write_what_set_writes` | T-A3-62 | |
| The independent watchdog resets a hung image; `WDT_RESET_AT_START` is entered, counted over resets, and the third since power-on is class 2 | `wdg.rs`, `main.rs`, `reset::Flags::wdt_reset_at_start`, `safety::counters` | A3.5; 0078 | `wdt_reset_at_start_on_either_watchdog_or_an_unexpected_stop_t_a3_15`, `watchdog_starts_are_counted_over_resets_and_the_third_is_class_2_t_a3_15_t_a3_38`, `the_counters_over_the_starts_of_an_update_activation_trial_hang_crash_and_power_cut_a1_8` | T-A3-15, -38 (reference model) | **Radio**: P-SYS-2 (the reset flags), P-SYS-9 (the counters over a reset; T-A3-60) |
| Class 2 faults hold until a reset; class 1 clears only with the current code, the condition gone, 10 s after the last entry | `safety::fault` | A3.5 | `classes_per_table_b8_3`, `first_cause_flags_and_class`, `class_2_is_latched_until_reset`, `class_1_clear_after_the_hold_off_with_the_condition_gone`, `fault_clear_of_a_class_1_code_after_10_s_t_a3_23` | T-A3-04, -05, -14, -23 (reference model) | |
| An update or a crashed trial never leaves the radio without a valid image; the calibration set and the secret survive every power cut | `crates/update`, `crates/store` | A1.8 U-5, U-6 | `crates/update/src/tests.rs` (a cut at every flash word and erase), the store's power-cut tests | | **Radio**: drill F1 (P-SYS-5) |
| No separate start-up self-test (0089): the checks run in their own places; code 18 is reserved and 19 names its check | `safety::fault` | A3.5; 0089 | `no_separate_self_test_code_18_is_reserved_and_19_names_its_check_0089` | | |
| Time is kept over flash work, so no timer runs short or long | `safety::timekeep` | B2.3 "Flash work" | `many_operations_in_a_row_lose_nothing`, `a_boundary_at_every_point_of_the_hand_over`, `without_it_time_is_lost_and_can_step_back` | T-B5-22 (pass) | |

## What only the radio can show

The A3.6 pin levels within 20 µs (scope). The unexpected-stop timing (drill F3). The reset flags
(P-SYS-2) and the counters over a reset (P-SYS-9). Every threshold of Table A3-2 with real sensors
and the PA's time course (P-SEN, P-PWR, P-RF). Keying itself and the A3.9a relay sequence (M4,
after Annex P). The vendor path for a return to stock (drill F1). Until then those rows are shown on
the host with simulated values only, and the lock (H1, first row) guards them on the radio.
