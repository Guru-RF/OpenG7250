# Boundary sweeps

`tools/boundary_mut.py` flips every <, <=, >, >= of a crate's non-test code at its boundary, and moves both bounds of every inclusive range, one mutant at a time with the crate's tests run. A survivor is a boundary without a test, or one where the flip changes nothing. This file is the state for r1.0: every survivor pinned by a named test, fixed, or explained.

- **safety** (f08d5cc): 74 mutants, 62 killed, 10 equivalent, 2 do not build; seven gaps pinned in that commit.
- **radio, update, proto, store** (item 22, rgate job mx52pnl5 at ad95e92): 175 mutants, 85 killed, 88 survived, 2 do not build. One survivor was a fault (dhcp_client.rs:254, fixed in 451219e); the others are below.

- **layout, ch394** (item 33, rgate job mx56z6wo at 85a2c31, in a git clone of its own under the job's temp directory): 29 mutants, 8 killed, 21 survived; 18 pinned, 3 equivalent (in the table below).
Never run the script on a shared clone (`tools/README.md`).

| Site | Mutant | Verdict |
|---|---|---|
| crates/radio/src/ddc.rs:340 | > -> >= | equivalent: a compile-time assertion on the ring size; the size in use is far from both bounds |
| crates/radio/src/ddc.rs:340 | <= -> < | equivalent: a compile-time assertion on the ring size; the size in use is far from both bounds |
| crates/radio/src/dhcp_client.rs:254 | < -> <= | a fault: fixed in 451219e (a renewal timed out at or after T2 rebinds at once) |
| crates/radio/src/duc_fifo.rs:97 | > -> >= | pinned: an_empty_fifo_has_no_oldest_packet_item_22 |
| crates/radio/src/gaps.rs:44 | < -> <= | equivalent: seq == n is a step of 0, returned as not newer two lines above |
| crates/radio/src/mgmt.rs:414 | >= -> > | pinned: multicast_sources_are_broadcast_ones_and_a_reply_may_fill_its_buffer_item_22 |
| crates/radio/src/mgmt.rs:558 | < -> <= | equivalent: the least-recently-used slot on a tie of ages; either is right |
| crates/radio/src/mgmt.rs:573 | < -> <= | pinned: the_management_timers_at_their_boundaries_item_22 (tests/mgmt.rs) (the auth-failure window) |
| crates/radio/src/mgmt.rs:622 | < -> <= | pinned: the_management_timers_at_their_boundaries_item_22 (tests/mgmt.rs) (the repeat window) |
| crates/radio/src/mgmt.rs:810 | < -> <= | pinned: the_management_timers_at_their_boundaries_item_22 (tests/mgmt.rs) (the challenge age) |
| crates/radio/src/mgmt.rs:815 | > -> >= | pinned: multicast_sources_are_broadcast_ones_and_a_reply_may_fill_its_buffer_item_22 |
| crates/radio/src/regmap.rs:391 | <= -> < | pinned: limit_tx_time_and_limit_fwd_power_take_exactly_the_built_in_value_item_22 |
| crates/radio/src/regmap.rs:399 | <= -> < | pinned: limit_tx_time_and_limit_fwd_power_take_exactly_the_built_in_value_item_22 |
| crates/radio/src/telemetry.rs:159 | >= -> > | pinned: boundaries_of_the_status_clock_a_two_point_table_and_swr_at_p_min_item_22 (the first packet at the start) |
| crates/radio/src/telemetry.rs:221 | < -> <= | pinned: boundaries_of_the_status_clock_a_two_point_table_and_swr_at_p_min_item_22 (a two-point table) |
| crates/radio/src/telemetry.rs:225 | <= -> < | equivalent: at a shared point both segments give the same value |
| crates/radio/src/telemetry.rs:285 | < -> <= | equivalent: isqrt(2) by the general path is 1, as the shortcut gives |
| crates/radio/src/telemetry.rs:375 | > -> >= | pinned: boundaries_of_the_status_clock_a_two_point_table_and_swr_at_p_min_item_22 (SWR at P_min) |
| crates/radio/src/mgmt/write.rs:35 | <= -> < | pinned: multicast_sources_are_broadcast_ones_and_a_reply_may_fill_its_buffer_item_22 |
| crates/radio/src/mgmt/write.rs:164 | > -> >= | not pinned (LOW): READ_LOG's page end; an entry that would fill the page exactly goes on the next page, flagged as more (A1.7), nothing is lost |
| crates/radio/src/mgmt/write.rs:217 | < -> <= | pinned: the_management_timers_at_their_boundaries_item_22 (tests/mgmt.rs) (the write session) |
| crates/radio/src/mgmt/write.rs:546 | > -> >= | pinned: an_allow_entry_of_a_32_bit_prefix_is_taken_33_is_not_item_22 (tests/mgmt.rs) |
| crates/update/src/image.rs:68 | < -> <= | pinned: the_image_check_and_the_stager_at_their_boundaries_item_22 (the shortest image, an image filling its slot, one byte over) |
| crates/update/src/image.rs:68 | > -> >= | pinned: the_image_check_and_the_stager_at_their_boundaries_item_22 (the shortest image, an image filling its slot, one byte over) |
| crates/update/src/image.rs:79 | <= -> < | pinned: the_image_check_and_the_stager_at_their_boundaries_item_22 (the stack pointer at the top of RAM) |
| crates/update/src/stage.rs:209 | > -> >= | pinned: the_image_check_and_the_stager_at_their_boundaries_item_22 (the minimum hardware revision) |
| crates/update/src/stage.rs:265 | < -> <= | not pinned (LOW): with exactly the mark's room free the flip compacts once more; correct either way, one erase; an exact free() is not reachable from the tests' API |
| crates/update/src/stage.rs:296 | < -> <= | not pinned (LOW): as stage.rs:265, for the verify's clear of the mark |
| crates/update/src/stage.rs:324 | >= -> > | pinned: the_image_check_and_the_stager_at_their_boundaries_item_22 (the block one past the last) |
| crates/proto/src/caprec_host.rs:136 | < -> <= | not pinned: the host end of the record (g7250ctl), not firmware; ctl's own tests |
| crates/proto/src/caprec_host.rs:241 | < -> <= | not pinned: the host end of the record (g7250ctl), not firmware; ctl's own tests |
| crates/proto/src/caprec_host.rs:249 | < -> <= | not pinned: the host end of the record (g7250ctl), not firmware; ctl's own tests |
| crates/proto/src/caprec_host.rs:260 | < -> <= | not pinned: the host end of the record (g7250ctl), not firmware; ctl's own tests |
| crates/proto/src/caprec_host.rs:157 | upper bound ..= -> .. | not pinned: the host end of the record (g7250ctl), not firmware; ctl's own tests |
| crates/proto/src/caprec_host.rs:157 | lower bound +1 | not pinned: the host end of the record (g7250ctl), not firmware; ctl's own tests |
| crates/proto/src/dhcp.rs:117 | < -> <= | pinned: dhcp_timers_given_by_the_server_must_be_strictly_inside_the_lease (tests/boundaries.rs) |
| crates/proto/src/dhcp.rs:131 | < -> <= | equivalent: a reply of exactly 241 bytes has room for the end option only, no message type, so it is no reply either way |
| crates/proto/src/dhcp.rs:140 | < -> <= | pinned: the_received_frame_gates_of_discovery_arp_and_dhcp (tests/boundaries.rs) (options ending at the datagram's end) |
| crates/proto/src/discovery.rs:47 | >= -> > | pinned: the_received_frame_gates_of_discovery_arp_and_dhcp (tests/boundaries.rs) (Set IP of 15 bytes) |
| crates/proto/src/discovery.rs:73 | > -> >= | equivalent: 255 capped to 255 |
| crates/proto/src/ipv4ll.rs:45 | < -> <= | pinned: the_received_frame_gates_of_discovery_arp_and_dhcp (tests/boundaries.rs) (an ARP frame of 42 bytes) |
| crates/proto/src/mgmt_host.rs:82 | < -> <= | not pinned: the host end of a package file (g7250ctl); a file of exactly a header fails the next checks either way |
| crates/proto/src/netcfg.rs:71 | >= -> > | pinned: netmask_and_host_address_ranges_of_own_subnet (tests/boundaries.rs) |
| crates/proto/src/netcfg.rs:82 | < -> <= | pinned: netmask_and_host_address_ranges_of_own_subnet (tests/boundaries.rs) |
| crates/proto/src/ratelimit.rs:40 | < -> <= | equivalent: the ring's index is (head + len) mod K either way, so the oldest reply found is the same |
| crates/proto/src/ratelimit.rs:108 | <= -> < | does not build (a const assertion): killed |
| crates/proto/src/ratelimit.rs:108 | <= -> < | does not build (a const assertion): killed |
| crates/proto/src/mgmt/mod.rs:270 | < -> <= | equivalent: a 4-byte frame with the magic is dropped two checks later (no request id) either way |
| crates/proto/src/mgmt/mod.rs:273 | >= -> > | pinned: the_a1_4_frame_steps_at_their_boundaries (tests/boundaries.rs) (7 bytes) |
| crates/proto/src/mgmt/mod.rs:276 | < -> <= | pinned: the_a1_4_frame_steps_at_their_boundaries (tests/boundaries.rs) (12 bytes) |
| crates/proto/src/mgmt/mod.rs:280 | >= -> > | pinned: the_a1_4_frame_steps_at_their_boundaries (tests/boundaries.rs) (14 bytes) |
| crates/proto/src/mgmt/mod.rs:322 | > -> >= | pinned: the_encoders_fill_their_buffer_exactly_and_refuse_one_byte_more (tests/boundaries.rs) (MAX_REQUEST and the buffer); the u16 payload bound cannot be reached under MAX_REQUEST: equivalent |
| crates/proto/src/mgmt/mod.rs:322 | > -> >= | pinned: the_encoders_fill_their_buffer_exactly_and_refuse_one_byte_more (tests/boundaries.rs) (MAX_REQUEST and the buffer); the u16 payload bound cannot be reached under MAX_REQUEST: equivalent |
| crates/proto/src/mgmt/mod.rs:322 | > -> >= | pinned: the_encoders_fill_their_buffer_exactly_and_refuse_one_byte_more (tests/boundaries.rs) (MAX_REQUEST and the buffer); the u16 payload bound cannot be reached under MAX_REQUEST: equivalent |
| crates/proto/src/mgmt/mod.rs:348 | > -> >= | pinned: the_encoders_fill_their_buffer_exactly_and_refuse_one_byte_more (tests/boundaries.rs) (MAX_REPLY and the buffer) |
| crates/proto/src/mgmt/mod.rs:348 | > -> >= | pinned: the_encoders_fill_their_buffer_exactly_and_refuse_one_byte_more (tests/boundaries.rs) (MAX_REPLY and the buffer) |
| crates/proto/src/mgmt/mod.rs:376 | < -> <= | pinned: the_a1_4_frame_steps_at_their_boundaries (tests/boundaries.rs) (a reply of exactly a header) |
| crates/proto/src/mgmt/payload.rs:233 | <= -> < | pinned: the_configuration_and_calibration_decoders_at_their_bounds (tests/boundaries.rs) (MAX_CONFIG) |
| crates/proto/src/mgmt/payload.rs:323 | > -> >= | pinned: the_configuration_and_calibration_decoders_at_their_bounds (tests/boundaries.rs) (MAX_ALLOW) |
| crates/proto/src/mgmt/payload.rs:455 | > -> >= | pinned: the_configuration_and_calibration_decoders_at_their_bounds (tests/boundaries.rs) (Block::encode) |
| crates/proto/src/mgmt/payload.rs:455 | < -> <= | pinned: the_configuration_and_calibration_decoders_at_their_bounds (tests/boundaries.rs) (Block::encode) |
| crates/proto/src/mgmt/payload.rs:464 | < -> <= | pinned: the_configuration_and_calibration_decoders_at_their_bounds (tests/boundaries.rs) (Block::decode) |
| crates/proto/src/mgmt/payload.rs:464 | > -> >= | pinned: the_configuration_and_calibration_decoders_at_their_bounds (tests/boundaries.rs) (Block::decode) |
| crates/proto/src/mgmt/payload.rs:537 | < -> <= | pinned: the_encoders_fill_their_buffer_exactly_and_refuse_one_byte_more (tests/boundaries.rs) (LogEntry) |
| crates/proto/src/mgmt/payload.rs:568 | > -> >= | pinned: the_encoders_fill_their_buffer_exactly_and_refuse_one_byte_more (tests/boundaries.rs) (stat) |
| crates/proto/src/mgmt/payload.rs:568 | < -> <= | pinned: the_encoders_fill_their_buffer_exactly_and_refuse_one_byte_more (tests/boundaries.rs) (stat) |
| crates/proto/src/mgmt/payload.rs:636 | >= -> > | pinned: the_configuration_and_calibration_decoders_at_their_bounds (tests/boundaries.rs) (a calibration entry with an empty value) |
| crates/proto/src/mgmt/tlv.rs:53 | > -> >= | pinned: the_encoders_fill_their_buffer_exactly_and_refuse_one_byte_more (tests/boundaries.rs) (TLV writer) |
| crates/proto/src/mgmt/tlv.rs:53 | > -> >= | pinned: the_encoders_fill_their_buffer_exactly_and_refuse_one_byte_more (tests/boundaries.rs) (TLV writer) |
| crates/store/src/lib.rs:323 | > -> >= | equivalent: the larger of two values on a tie |
| crates/store/src/lib.rs:336 | > -> >= | equivalent: sequence numbers are unique per sector, so the two never meet at equality; bad > 0 is a count of unreadable words, at least 1 when there is one |
| crates/store/src/lib.rs:336 | > -> >= | equivalent: sequence numbers are unique per sector, so the two never meet at equality; bad > 0 is a count of unreadable words, at least 1 when there is one |
| crates/store/src/lib.rs:413 | > -> >= | equivalent: sequence numbers are unique per sector, so the two never meet at equality |
| crates/store/src/lib.rs:427 | > -> >= | equivalent: sequence numbers are unique per sector, so the two never meet at equality |
| crates/store/src/lib.rs:439 | > -> >= | equivalent: sequence numbers are unique per sector, so the two never meet at equality |
| crates/store/src/lib.rs:453 | < -> <= | equivalent: addresses are word-aligned inside the sector by construction, the bounds are a guard |
| crates/store/src/lib.rs:453 | > -> >= | equivalent: addresses are word-aligned inside the sector by construction, the bounds are a guard |
| crates/store/src/lib.rs:477 | < -> <= | not pinned (LOW): a C-3 state record with exactly its room left; the flip skips it, and the erase it protects then is not done either (ReadBack), the safe side |
| crates/store/src/lib.rs:507 | > -> >= | equivalent: room == kept gives 0 by both branches |
| crates/store/src/lib.rs:541 | > -> >= | pinned: a_record_of_exactly_max_payload_is_kept_..._item_22 (a record of exactly MAX_PAYLOAD read back after a reopen); a record ending exactly at the sector's end: equivalent, the next word is past the sector |
| crates/store/src/lib.rs:541 | > -> >= | pinned: a_record_of_exactly_max_payload_is_kept_..._item_22 (a record of exactly MAX_PAYLOAD read back after a reopen); a record ending exactly at the sector's end: equivalent, the next word is past the sector |
| crates/store/src/lib.rs:611 | > -> >= | equivalent: sequence numbers are unique per sector, so the two never meet at equality |
| crates/store/src/lib.rs:674 | > -> >= | pinned: a_record_of_exactly_max_payload_is_kept_..._item_22 (put) |
| crates/store/src/lib.rs:705 | >= -> > | pinned: a_record_of_exactly_max_payload_is_kept_..._item_22 (reserve of exactly the free room) |
| crates/store/src/lib.rs:715 | >= -> > | not pinned: fill_until_free is a test build's helper (test-fill-store), not in a product image |
| crates/store/src/lib.rs:742 | > -> >= | pinned: a_record_of_exactly_max_payload_is_kept_..._item_22 (replace) |
| crates/store/src/lib.rs:760 | < -> <= | not pinned (LOW): with exactly one word left the flip compacts for the factory-reset mark instead of writing it; both finish the reset (A1.6a), one erase more |
| crates/store/src/lib.rs:828 | > -> >= | not pinned (LOW): the start check's comparison of a stale sector's record of exactly 64 bytes; the flip calls it Other, which keeps the sector (the safe side) |
| crates/store/src/lib.rs:848 | > -> >= | pinned: a_record_of_exactly_max_payload_is_kept_..._item_22 (write_limits) |
| crates/store/src/lib.rs:865 | > -> >= | equivalent in effect: at an equal number the flip writes a redundant state record; the judgment at the next start is the same |
| crates/layout/src/header.rs:67 | < -> <= (twice) | pinned: the_header_round_trips_its_revision_up_to_16_bytes_and_parses_from_exactly_its_length (layout tests/boundaries.rs) |
| crates/layout/src/header.rs:95 | < -> <= | pinned: the_header_round_trips_its_revision_up_to_16_bytes_and_parses_from_exactly_its_length (layout tests/boundaries.rs) |
| crates/layout/src/header.rs:168 | < -> <=, > -> >= (twice) | pinned: the_image_check_and_seal_at_their_length_and_vector_bounds (layout tests/boundaries.rs) |
| crates/layout/src/header.rs:177 | > -> >=, <= -> < | pinned: the_image_check_and_seal_at_their_length_and_vector_bounds (layout tests/boundaries.rs) |
| crates/layout/src/header.rs:186 | < -> <= | pinned: the_image_check_and_seal_at_their_length_and_vector_bounds (layout tests/boundaries.rs) |
| crates/layout/src/header.rs:198 | < -> <= | pinned: the_header_round_trips_its_revision_up_to_16_bytes_and_parses_from_exactly_its_length (layout tests/boundaries.rs) (to_bytes) |
| crates/layout/src/lib.rs:45 | <= -> < | pinned: a_range_is_empty_at_start_equals_end_and_a_span_touching_it_does_not_overlap (layout tests/boundaries.rs) |
| crates/layout/src/lib.rs:61 | > -> >= | pinned: a_range_is_empty_at_start_equals_end_and_a_span_touching_it_does_not_overlap (layout tests/boundaries.rs) |
| crates/layout/src/select.rs:103 | > -> >= | equivalent: boot records are numbered in turn, so two never share a sequence number |
| crates/ch394/src/lib.rs:280 | > -> >= (twice) | pinned: the_buffer_and_length_gates_at_their_boundaries_item_33 (ch394 tests/model.rs) |
| crates/ch394/src/lib.rs:327 | < -> <= | pinned: the_buffer_and_length_gates_at_their_boundaries_item_33 (ch394 tests/model.rs) (a header-only datagram) |
| crates/ch394/src/lib.rs:340 | > -> >= | equivalent: a read of 0 bytes changes nothing |
| crates/ch394/src/lib.rs:373 | < -> <= | pinned: the_buffer_and_length_gates_at_their_boundaries_item_33 (ch394 tests/model.rs) (an empty MACRAW frame) |
| crates/ch394/src/lib.rs:383 | > -> >= | equivalent: a read of 0 bytes changes nothing |
| crates/ch394/src/lib.rs:398 | > -> >= | pinned: the_buffer_and_length_gates_at_their_boundaries_item_33 (ch394 tests/model.rs) (MACRAW at exactly the free room) |
| crates/ch394/src/lib.rs:447 | > -> >= | pinned: the_buffer_and_length_gates_at_their_boundaries_item_33 (ch394 tests/model.rs) (a datagram of exactly the buffer) |
| crates/ch394/src/lib.rs:451 | > -> >= | pinned: the_buffer_and_length_gates_at_their_boundaries_item_33 (ch394 tests/model.rs) (and of exactly the free room) |
