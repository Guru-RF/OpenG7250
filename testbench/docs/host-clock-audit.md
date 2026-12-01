# Host-clock waits in the bench: the audit of 2 Dec 2026

Every wait that the bench times on the host's clock, and what it does now. The coordinator's item 4 (PLAN 35):
the waits that judge something hold for radio time, so a slow emulator neither loses a late answer nor lets a
late datagram pass a negative; on the model and the radio the clock keeps host time and nothing changes.

## 1. Central: every Host and Mgmt wait

`p2.Host.recv` holds its timeout in host time and, where a test sets a radio clock (`Host.radio_clock`, set by
`core.run_one` for each test: hw.observe on an emulator), in radio time too; the host wait gives up after
`core.WALL_CAP`. Every Host wait is built on it (`recv_alive`, `drain`, `discover`, `write`, `cap_request`,
`status_count`, `stop`'s settle), and `Mgmt.listen` (under `raw`, `req`, `authed`, `send_retransmit`) holds the
same way. So these sites need no change of their own:

| File | Host and Mgmt waits |
|---|---|
| drill.py | 13 |
| mgmt.py | 9 |
| p2.py | 14 |
| t_a2.py | 22 |
| t_a3.py | 1 |
| t_a3_emu.py | 16 |
| t_atu.py | 7 |
| t_auth.py | 6 |
| t_b10_more.py | 30 |
| t_b5_more.py | 85 |
| t_cw.py | 7 |
| t_details.py | 35 |
| t_dhcpmode.py | 11 |
| t_emu_a3.py | 7 |
| t_emu_b10.py | 1 |
| t_flash.py | 30 |
| t_installer.py | 28 |
| t_linklocal.py | 2 |
| t_log.py | 4 |
| t_m3_atu.py | 10 |
| t_m3_b11.py | 1 |
| t_m3_caps.py | 8 |
| t_m3_drops.py | 8 |
| t_m3_faults.py | 2 |
| t_m3_keying.py | 5 |
| t_m3_power.py | 1 |
| t_m3_rfpath.py | 8 |
| t_mgmt.py | 80 |
| t_p2.py | 96 |
| t_radio_bodies.py | 43 |
| t_setip.py | 3 |
| t_stale.py | 1 |
| t_store.py | 11 |
| t_stored.py | 5 |
| t_tx_locked.py | 51 |
| t_unarmed.py | 8 |
| t_update.py | 68 |
| update.py | 3 |
| all | 740 |

## 2. Loops timed on `time.monotonic()`

A loop that ends on host time runs short in radio time on a slow emulator. `p2.Elapsed(s)` ends it when s has
passed in host and radio time.

| File:line | Now |
|---|---|
| drill.py:71 | converted: Elapsed |
| t_a2.py:161 | converted: Elapsed |
| t_atu.py:55 | converted: Elapsed |
| t_cw.py:155 | converted: Elapsed |
| t_cw.py:350 | kept: a 5 s wall cap around a poll, not a measured window |
| t_m3_atu.py:61 | converted: Elapsed |
| t_mgmt.py:498 | kept: a 900 s wall cap around a poll |
| t_p2.py:980 | converted: Elapsed |
| t_radio_bodies.py:764 | converted: Elapsed |
| t_radio_bodies.py:863 | converted: Elapsed |
| t_radio_bodies.py:915 | converted: Elapsed |
| t_radio_bodies.py:1077 | kept: T-B9-03/-05 time pushes by host timestamps on purpose: needs-radio, where host time is radio time |
| t_radio_bodies.py:1088 | kept: as above (fast registers during TX) |
| t_tx_locked.py:71 | kept: a wall cap around an hw.observe poll in radio time |
| t_tx_locked.py:347 | converted: Elapsed |
| t_update.py:267 | converted: Elapsed |

## 3. `time.sleep` calls

| File:line | Now |
|---|---|
| core.py:267 | kept: a fixture retry or request pacing (A1.10 S4) |
| core.py:375 | kept: a step of core.radio_poll, which runs on the radio's clock |
| mgmt.py:120 | kept: a fixture retry or request pacing (A1.10 S4) |
| mgmt.py:127 | kept: a step of a loop that runs on the radio's clock already |
| mgmt.py:338 | converted: radio_pause (host and radio time) |
| p2.py:242 | kept: sub-millisecond pacing of a send loop (a busy-wait step) |
| p2.py:380 | converted: radio_pause (host and radio time) |
| p2.py:417 | radio_pause without a radio clock (the radio, the drill): host time is radio time |
| p2.py:426 | the radio_pause helper's own step |
| p2.py:587 | kept: a fixture retry or request pacing (A1.10 S4) |
| t_a2.py:89 | kept: a step of a loop that runs on the radio's clock already |
| t_a2.py:541 | converted: radio_pause (host and radio time) |
| t_a2.py:550 | converted: radio_pause (host and radio time) |
| t_a3.py:35 | kept: a settle around a fixture call (the fixture's answer judges) |
| t_a3_emu.py:207 | kept: a step of a loop that runs on the radio's clock already |
| t_b5_more.py:472 | kept: a pause before a wait_reachable poll (its own timeout judges) |
| t_cw.py:158 | converted: inside an Elapsed loop (host and radio time) |
| t_cw.py:172 | kept: the CWX elements' send spacing (the stimulus; key.log judges in radio time) |
| t_cw.py:199 | kept: sub-millisecond pacing of a send loop (a busy-wait step) |
| t_cw.py:402 | kept: the CWX elements' send spacing (the stimulus; key.log judges in radio time) |
| t_cw.py:404 | converted: radio_pause (host and radio time) |
| t_details.py:56 | kept: a step of a loop that runs on the radio's clock already |
| t_details.py:292 | kept: a pause before a wait_reachable poll (its own timeout judges) |
| t_details.py:623 | kept: a pause before a wait_reachable poll (its own timeout judges) |
| t_details.py:671 | kept: a pause before a wait_reachable poll (its own timeout judges) |
| t_details.py:735 | kept: a retransmission spacing (the reply's wait is radio-held, Mgmt.listen) |
| t_details.py:747 | converted: radio_pause (host and radio time) |
| t_details.py:751 | kept: a step of a loop that runs on the radio's clock already |
| t_details.py:755 | kept: a retransmission spacing, timed on the radio's clock (now()) |
| t_details.py:891 | kept: a pause before a wait_reachable poll (its own timeout judges) |
| t_details.py:1011 | kept: a pause before a wait_reachable poll (its own timeout judges) |
| t_dhcpmode.py:424 | kept: a pause before a wait_reachable poll (its own timeout judges) |
| t_dhcpmode.py:446 | kept: a step of a loop that runs on the radio's clock already |
| t_dhcpmode.py:633 | kept: a pause before a wait_reachable poll (its own timeout judges) |
| t_dhcpmode.py:754 | kept: a pause before a wait_reachable poll (its own timeout judges) |
| t_dhcpmode.py:758 | kept: a pause before a wait_reachable poll (its own timeout judges) |
| t_flash.py:1352 | kept: a pause before a wait_reachable poll (its own timeout judges) |
| t_flash.py:1396 | kept: a pause before a wait_reachable poll (its own timeout judges) |
| t_flash.py:1476 | converted: radio_pause (host and radio time) |
| t_installer.py:290 | kept: a settle before a state poll (has_state retries) |
| t_installer.py:357 | kept: a settle before a state poll (has_state retries) |
| t_linklocal.py:279 | kept: a step of a loop that runs on the radio's clock already |
| t_linklocal.py:303 | kept: a step of a loop that runs on the radio's clock already |
| t_linklocal.py:431 | kept: a step of a loop that runs on the radio's clock already |
| t_linklocal.py:551 | kept: a pause before a wait_reachable poll (its own timeout judges) |
| t_log.py:142 | kept: a pause before a wait_reachable poll (its own timeout judges) |
| t_log.py:204 | kept: a pause before a wait_reachable poll (its own timeout judges) |
| t_log.py:217 | kept: a pause before a wait_reachable poll (its own timeout judges) |
| t_m3_caps.py:295 | kept: sub-millisecond pacing of a send loop (a busy-wait step) |
| t_m3_caps.py:474 | kept: sub-millisecond pacing of a send loop (a busy-wait step) |
| t_m3_caps.py:790 | converted: radio_pause (host and radio time) |
| t_m3_caps.py:851 | kept: sub-millisecond pacing of a send loop (a busy-wait step) |
| t_m3_power.py:67 | kept: sub-millisecond pacing of a send loop (a busy-wait step) |
| t_mgmt.py:512 | kept: a poll step inside a 900 s wall cap |
| t_mgmt.py:560 | converted: radio_pause (host and radio time) |
| t_mgmt.py:567 | kept: a retransmission spacing (the reply's wait is radio-held, Mgmt.listen) |
| t_mgmt.py:607 | kept: a fixture retry or request pacing (A1.10 S4) |
| t_mgmt.py:826 | converted: radio_pause (host and radio time) |
| t_mgmt.py:879 | converted: radio_pause (host and radio time) |
| t_mgmt.py:930 | kept: a pause before a wait_reachable poll (its own timeout judges) |
| t_p2.py:87 | converted: radio_pause (host and radio time) |
| t_p2.py:100 | converted: radio_pause (host and radio time) |
| t_p2.py:299 | converted: radio_pause (host and radio time) |
| t_p2.py:347 | converted: radio_pause (host and radio time) |
| t_p2.py:349 | converted: radio_pause (host and radio time) |
| t_p2.py:417 | converted: radio_pause (host and radio time) |
| t_p2.py:487 | converted: radio_pause (host and radio time) |
| t_p2.py:489 | converted: radio_pause (host and radio time) |
| t_p2.py:902 | converted: radio_pause (host and radio time) |
| t_p2.py:1127 | kept: sub-millisecond pacing of a send loop (a busy-wait step) |
| t_p2.py:1146 | kept: the B11.6a burst spacing (the stimulus; the radio's own record judges) |
| t_p2.py:1159 | kept: the B11.6a burst spacing (the stimulus; the radio's own record judges) |
| t_p2.py:1166 | converted: radio_pause (host and radio time) |
| t_radio_bodies.py:337 | converted: radio_pause (host and radio time) |
| t_radio_bodies.py:372 | kept: a pause before a wait_reachable poll (its own timeout judges) |
| t_radio_bodies.py:410 | kept: a pause before a wait_reachable poll (its own timeout judges) |
| t_radio_bodies.py:465 | kept: a pause before a wait_reachable poll (its own timeout judges) |
| t_radio_bodies.py:601 | converted: radio_pause (host and radio time) |
| t_setip.py:115 | kept: a pause before a wait_reachable poll (its own timeout judges) |
| t_setip.py:174 | converted: radio_pause (host and radio time) |
| t_store.py:103 | kept: a step of a loop that runs on the radio's clock already |
| t_stored.py:57 | kept: a step of a loop that runs on the radio's clock already |
| t_stored.py:117 | kept: a pause after RESTART; the caller's wait_reachable judges |
| t_stored.py:123 | kept: a settle around a fixture call (the fixture's answer judges) |
| t_stored.py:167 | kept: a pause before a wait_reachable poll (its own timeout judges) |
| t_stored.py:187 | kept: a pause before a wait_reachable poll (its own timeout judges) |
| t_tx_locked.py:73 | kept: a settle around a fixture call (the fixture's answer judges) |
| t_tx_locked.py:305 | converted: radio_pause (host and radio time) |
| t_tx_locked.py:350 | converted: inside an Elapsed loop (host and radio time) |
| t_tx_locked.py:353 | converted: radio_pause (host and radio time) |
| t_tx_locked.py:372 | kept: a pause before a wait_reachable poll (its own timeout judges) |
| t_tx_locked.py:398 | converted: radio_pause (host and radio time) |
| t_unarmed.py:78 | kept: a keepalive feed (more often in radio time on a slow emulator: harmless) |
| t_update.py:40 | kept: a pause before a wait_reachable poll (its own timeout judges) |
| t_update.py:229 | kept: a pause before a wait_reachable poll (its own timeout judges) |
| t_update.py:431 | kept: a pause before a wait_reachable poll (its own timeout judges) |
| t_update.py:444 | kept: a step of a loop that runs on the radio's clock already |
| t_update.py:480 | kept: a settle around a fixture call (the fixture's answer judges) |
| t_update.py:606 | kept: a pause before a wait_reachable poll (its own timeout judges) |
| t_update.py:661 | kept: a pause before a wait_reachable poll (its own timeout judges) |
| t_update.py:895 | kept: a pause before a wait_reachable poll (its own timeout judges) |
| t_update.py:916 | kept: a pause before a wait_reachable poll (its own timeout judges) |
| t_update.py:1271 | kept: a pause before a wait_reachable poll (its own timeout judges) |
| t_update.py:1297 | kept: a pause before a wait_reachable poll (its own timeout judges) |

## 4. Already on the radio's clock before the audit

`core.radio_wait`, `core.radio_poll`, `core.judge_silent` (and `p2.none_for`, `discovery_silent`, `collect_for`
on it), `t_m3_b11.connected_wait`, `mgmt.send_retransmit`, `t_atu.read` (03b7184), the I&Q feed's pacing.

## 5. Left on host timestamps, on purpose

- T-B9-03 and T-B9-05 (t_radio_bodies): the push intervals by host timestamps; needs-radio, where host time is
  radio time.
- T-B5-01 (t_p2): the stream stop after the watchdog by net.log's radio times where offered; the host-time
  fallback runs on the model only.
- t_p2's B11.6a pair bursts (10 ms and sub-ms send spacing): the spacing is the stimulus, judged by the radio's
  own record of arrival (rf.log ptt_edge or the counters), not by a host window.
