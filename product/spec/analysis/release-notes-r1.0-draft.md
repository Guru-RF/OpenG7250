# Release notes r1.0 — second draft

- Status: analysis, 2026-12-05; a draft, not a release (PLAN 26). Changes nothing normative. r1.0
  is not built or tagged; its version, date and contents are ON8ST's to fix. This draft replaces the
  first one (2026-12-01, corrected on fw's check S1–S7) and states the position after ON8ST accepted
  0084–0121 on 2026-12-05 (updated the same day for 0117–0121 and the check of the radio-only
  skips; updated 2026-12-06 for spec 1.1, tagged, and 0122–0126, accepted after it; updated 2026-12-07 for 0127, 0128 and the 0105 addendum; updated 2026-12-11 for 0129–0134 and
  the host-visible editorial changes after 1.1; updated 2026-12-13 for 0135–0138, the DDC0 loss
  note, and what transmit needs besides the stored set, on fw's release-notes check against the
  release build of fw/v2-m1 37c15733, and for the host-visible editorial changes of 2026-12-11 and
  2026-12-12; updated 2026-12-16 for 0139–0144 and the host-visible editorial changes after 0142;
  updated 2026-12-19 for 0145; updated 2026-12-20 for the firmware at fw/v2-m1 3683aa56, cleared by
  the gate up to review 182: section 4.4; updated the same day for 0146 and the correction of 0060
  and 0134 after HIS 80 at his/next 4333c01a; updated 2026-12-22 for 0147 and 0148, and the same
  day for the firmware at fw/v2-m1 d0421b5a: section 4.5, PLAN 26; and for 0149 (a1): section 4.1;
  updated 2026-12-23 for fw/v2-m1 dedd9601 and 0150: section 4.5; updated 2026-12-24 for 0151,
  MIT: section 6; updated 2027-01-02 for 0158 (1b) and (4a): section 2; updated 2027-01-02 for 0157 (a): section 2; updated 2027-01-02 for 0156 (a): section 2; updated 2027-01-02 for 0155 (b): section 2; updated 2026-12-28 for 0154 (a): section 2; updated 2026-12-31 for the sample-ready guard's no-sleep requirement (spec d16856a9) and `wdg_gap_max_ms` as a lower bound only: section 4.3; updated 2026-12-27 for the unkeyed relays' state (A3.1b, until P-RF-1): section 4.1; updated 2026-12-27 for the counted run on 0cec9687: section 6; updated 2026-12-27 for fw/v2-m1 63ed54e0 and the 08e38ede set: section 6; updated 2026-12-27 for T-B10-51's fault and 440's withdrawal: section 6; updated 2026-12-27 for 0153 (a): section 2; updated 2026-12-27 for the emulator's test-method limits: section 4.6; updated 2026-12-27 for T-A3-81 (a) judged from the radio's arrival and T-B11-18's extra `rx_late`: section 6; updated 2026-12-27 for DDC0 at 192 ksps beside an armed DUC stream: section 4.1; updated 2026-12-27 for emu's reruns on the cd323efe set: section 6; updated 2026-12-27 for fw/v2-m1 cd323efe and the widened keying stop: section 6; updated 2026-12-27 for fw/v2-m4 after 07d02618 and emu's reruns: section 6; updated 2026-12-27 for the unkey order found by emu on f3857a77: section 6; updated 2026-12-27 for fw-m4's note on `CLEAR_CALIBRATION`: section 4.3; updated 2026-12-26 for fw/v2-m1 371fe598 and the 660a2a4e count: section 6; updated 2026-12-26 for 0152 (b1) applied on the 660a2a4e count: sections 2, 4.1 and 6; updated 2026-12-26 for ON8ST's words of that day (0152 (b1) conditional, the spec 1.2 tag, ctl's licence by fw-m4): sections 2, 4.1 and 6; updated 2026-12-25 for 0152: the list of decisions, the DDC0 keyed paragraph and
  the open list; and the same day, section 6 against the branches: the dedd9601 count's
  firmware fixes and their rerun, the licence by branch, the TX path's state).
- Sources: the spec at spec/draft 9b27f505, for 0147 and 0148 at the commit that adds this update (header, parts A and B, Annex P, Annex X1); design note
  §6; `product-handover.md`; `analysis/m3-evidence.md` and `analysis/m4-evidence.md` (what is not
  shown); `analysis/measurement-protocols.md`; `analysis/r1.0-readiness.md`;
  `analysis/skips-radio-only-check-m1-m5.md`; the cleared HIS as
  the spec cites it; for section 4.4 the firmware's `CHANGELOG.md`, history and
  `docs/ddc0-bring-up.md` on fw/v2-m1 3683aa56; for section 4.5 the commits on fw/v2-m1 up to
  dedd9601 (2026-12-22) and the flash rule as openg7250 relays it. Facts come from the spec and the project's status only.

## 1. What r1.0 is

Firmware for the **main unit** of the Xiegu G7250, replacing its stock firmware. The controller
(head) keeps its stock firmware (0023). r1.0 contains milestones M1 to M5, transmit included
(design note §6; 0036; 0115 (a)).

- **Level 1, G7250-P2:** openHPSDR Protocol 2 (0016), board type 200 (0002), found by standard P2
  discovery. A P2 host that knows board type 200 reads the capability record (B4) and the G7250
  register map (B8).
- **The DSP runs on the host** (spec header, level 1; 0011, 0016). The radio sends and receives
  I&Q; demodulation, filtering and audio are the host's. Level 2 (TCI, DSP in the radio) waits for
  gate G6 and is not in r1.0 (0011).
- **Transmit is locked until measured.** Every unit starts with safe placeholders (Annex P, Table
  P-1). Transmit stays disabled until the freeze rule is met (Annex P; 0035, 0096); until then
  record `tx` bit 4 is 0 and every arm gets `NOT_CALIBRATED` (A1.12 item 3). The rule needs two
  things: the unit's calibration set holds every unit value it names, and the build holds the
  board values it names and the fact and drill result it names, P-TX-1 and P-SYS-9 (0094). r1.0 reads the stored set at start and sets
  bit 4 from both (0115 (a)). A build that holds none of them, as the current release
  build does, keeps bit 4 at 0 whatever the stored set holds: those values come with a later build,
  once a spec change fixes them (0094 item 3). Keying also needs the key sequence of A3.9a, which
  waits for the HIS key-sequence facts (`analysis/m4-firmware-tx-path.md` section 3), and the first
  key needs P-SYS-1 shown or a mitigation decided (0093) and ON8ST's go. r1.0 is released only once M4 is closed (0115 point 2; 0109); until then a build is
  a pre-release.

### 1.1 What it does

- **Receive (M1):** one DDC (DDC0) at 48, 96 and 192 ksps, and 384 ksps once the SPI link to the
  network controller is shown fast enough (P-NET-1; B6). 24-bit samples, Big-Endian (B6.3).
- **Control and telemetry (M2):** frequency, filters and the standard P2 fields; G7250 functions in
  the register map (0005); forward, reverse and exciter power and supply in the High Priority status
  as raw words with this unit's constants in the record (B9.3; Table P-2, 0095); G7250 telemetry
  registers (B9.5), raw sensor words (`GET_SENSORS_RAW`, 0098); wideband data, 4096 samples at
  20 frames/s (B6.10). Until the set holds P-SEN-1 the record carries the build's placeholder
  constants, and `SENSOR_VALID` keeps power and supply readings invalid.
- **Watchdog and safety (M3):** one owner per session, identified by IP address and port (A2.2);
  host loss, takeover, reset and every limit lead to the specified safe state (A3, B5.6); safety
  timing does not depend on network load (A3.10).
- **Transmit (M4):** an explicit arm with a token (B10.2), the P2 transmit bit, TX I&Q at 192 ksps
  and 24 bits (B10.6), drive level capped at the key (0085) on one drive path (0086), and the
  limits of Table A3-2. A host declares its TX mode class before arming (B10.3). The arm opens
  nothing by itself (0088); a band at 0 W is closed (0084). All of it is reachable only once
  transmit is unlocked as section 1 says.
- **Management channel (M5):** its own UDP port, 7251 (A1.3): identification, HMAC authentication
  with a first-secret window (A1.10), configuration (A1.6), the log (A1.7), statistics, the
  calibration set (A1.12), and firmware update in two slots with a trial boot and rollback (A1.8).
  The reference client is g7250ctl (0037).
- **Network:** 10/100 Mbit/s Ethernet (B2.2). DHCP with an IPv4 link-local fallback is the factory
  default, and a static address can be set (A1.11; 0035).

### 1.2 What r1.0 does not do

- Level 2 (TCI, part C): waits for gate G6 (0011).
- The local PTT and KEY inputs on the main unit are not used (0030).
- No audio through the main unit's codec (0031); no P2 DDC audio stream to the radio, port 1028
  (0017).
- No standalone operation of the controller while level 1 runs (A3.7).
- No return to stock over the network: the streaming installer of A1.8a item 3 is not in r1.0
  (0114 (b)); see 5.4.
- Package signatures: the signature field of the update header is reserved and empty (A1.8).
- No confidentiality on the management channel (A1.10).

## 2. The decisions in force

- Spec version 1.0 (tag `spec-v1.0`, 2026-11-21) applies decisions 0001–0066.
- Spec version 1.1 (tag `spec-v1.1`, tag object 9fb579a on ebe02c9, 2026-12-06) adds 0067–0121,
  all accepted by ON8ST: 0067–0083 (2026-11-22 to 2026-11-27), 0084–0115 (2026-12-05, as the answer
  sheet recommends: (a) throughout, except 0094 (b), 0113 (c), 0114 (b), 0115 (a)), and 0116–0121
  (2026-12-05, each (a)). `spec/CHANGELOG.md` lists them under "1.1".
- After 1.1, accepted by ON8ST on 2026-12-06: 0122 (b), 0123–0128 (each (a)), listed under "After
  1.1" (not a version). Accepted after them: 0129–0133 (2026-12-09) and 0134 (2026-12-10), each
  (a). Then 0135 (2026-12-11), 0136 and 0137 (2026-12-12) and 0138 (2026-12-13), each (a); 0139
  (2026-12-13), 0140 (2026-12-14), 0141–0143 (2026-12-15) and 0144 (2026-12-16), each (a), 0145 (2026-12-19, (c)), 0146 (2026-12-20, (a)), 0147
  (2026-12-21, (b)), 0148 (2026-12-22, (c)), 0149 (2026-12-22, (a1)) and 0150 (2026-12-22, (a));
  0151 (2026-12-24, MIT) and 0152 (2026-12-25, (a) with (b) as fallback and (i); (b) decided
  conditionally on 2026-12-26: (b1) if the count measures under 10 % margin; applied the same day,
  the count at 660a2a4e measuring 0.3 %); 0153 (2026-12-27, (a)); 0154 (2026-12-28, (a)); 0155 (2027-01-02, (b)); 0156 (2027-01-02, (a)); 0157 (2027-01-02, (a)); 0158 (2027-01-02, (1b) and (4a)). 0151 changes no requirement;
  0152 (b1) changes one: High Priority status comes every 2 ms, not 1 ms, while keyed beside the
  owner's DUC stream (B9.4; Annex X1 D37); 0153 (a) another: an edge that waits on an unkey waits
  at most `t_rf_off` + `t_step` + `t_settle` from the later of the edge and the unkey, `t_step`
  1 ms, so `t_rf_off` + `t_settle` must be at most 97.75 ms (A3.9a item 3, B10.5); 0154 (a) a third:
  outside flash work a masked section is shorter than one sample-ready period, and a masked hang
  while keyed is bounded only by the watchdog's 2.177 s, the last resort (A3.10); 0155 (b) a fourth: every image built for a radio refuses every CWX request, fail-closed, until a spec version specifies the DUC CW ramp (B10.5b item 4); 0156 (a) a fifth: one input that cannot be read is one trip in `TRIP_COUNT`, the `SENSOR_IMPLAUSIBLE` fault entry for the same reader not counted again (above Table A3-2, Table B8-2); 0157 (a) a sixth: while keyed the DUC FIFO holds at least 4800 samples, 25 ms at 192 ksps (B10.7, P-TIM-2); 0158 (1b) and (4a) a seventh: every interrupt source from outside the core is counted and shed past the cap, and under a storm, keyed or not, the safety timing and the independent watchdog's refresh keep their timing (A3.10; T-A3-86). r1.0 implements
  spec 1.2, a tag on spec/draft cut just before the PR with 0122–0158 in its version note (ON8ST, 2026-12-26; `analysis/spec-1.2-version-note-draft.md`);
  the tag waits for ON8ST's separate go.
- Those that shape r1.0 most since 1.0:
  - transmit and limits: 0084–0091, 0107, 0108, 0116, 0118 (`LIMIT_FWD_POWER` against the per-band
    limits);
  - the evidence that closes M3 and M4: 0092, 0093, 0109;
  - Annex P and the calibration: 0094–0097, 0102, 0105, 0106, 0112, 0113, 0119 (set values checked
    against the build's), 0120 (a stored set judged per entry at every start);
  - after 1.1: P-ATU-1 a board value, built in like P-ANT-1 (0122); the measurement build's
    provisional RF-path values (0123), DUC I&Q under its flag (0124) and its unkeyed RF-path test,
    `RF_PATH_TEST` (0125); a `SET_CONFIG` while armed with no item that drops the arm is refused
    with 50 (0126); the unkeyed RF-path test's ATU latch and SEND probe (0127); the 50 MHz keyed step
    under the flag's cap in a measurement build (0128); two emulator-only test builds that are
    never a product, one that keys (0129) and one that runs DDC0 (0134), Annex P "Emulator test
    builds"; the RX loss counters `rx_lost` and `rx_late` in `GET_STATS` (0130); an RF off that
    keeps failing at an unkey (0131); a 100 ms bound on stopping the streams (0132); how many
    destinations and sources the rate limits track (0133); how many addresses the
    authentication-failure limit tracks (0135); a P-PWR-1 whose power falls as drive rises is
    refused (0136); P-SEN-2's plausible raw-word range per sensor (0137); a T3 set below T2 or T1
    lowers them in force (0138); the tolerance of the High Priority status period (0139) and of the
    register-map push and wideband frame periods (0140); the DUC I&Q bursts port 1029 takes without
    loss (0141); DDC0 and DUC I&Q on one network bus: DDC0's pause while keyed above the new record
    field `ddc0_keyed_max`, capability record version 1.2, and High Priority at 10 ms beside a DUC
    stream (0142); when a DUC stream has ended (0143); a DDC0 set-up that waits for the safe state
    while armed or keyed (0144); DDC0 keyed beside a DUC stream only in the DUC's slack (0145); the FPGA's TX enable bit
    kept clear in every P-RX-2 entry (0146); a backstop when the radio stalls while keyed: the
    drive and bias at VrefL and a reset about 525 ms after the last High Priority packet (at the default `KEYED_TIMEOUT`) instead of
    the watchdog's 2 s, and 20 ms after the limits' tick stops (0147); DDC0 keyed beside a DUC
    stream pauses with reason 17 while the host's I&Q is not far enough ahead (0148); the core
    clock stays at 64 MHz for r1.0, so DDC0 at 192 ksps has counted losses (0149); a fourth
    emulator test build in P-RF-3's threshold mode, test-only (0150);
  - new registers and commands: 0098–0101, 0103; the store map: 0104;
  - the network: 0110, 0111, 0117 (a MAC address when the CH394 gives none), 0121 (Set IP stored
    at most once per 60 s);
  - r1.0's scope: 0114 (b), no streaming installer; 0115 (a), the run-time TX path.
- Key decisions by area: board type and record 0002, 0003; streams and rates 0004; control and
  telemetry 0005, 0006; watchdog and safety 0007; management channel 0008; two levels 0011;
  unknown hosts receive only 0015; P2 instead of P1 0016; installation and return to stock 0024,
  0025, 0028; the v1.0 freeze choices 0035; transmit in r1.0 0036; the receive frame from factory
  calibration 0060.

## 3. Measurements still to come

None of these values is measured yet. They are set per unit on the measurement days
(`analysis/measurement-protocols.md`), with a measurement build that is never a release (0105,
0112; it shows itself by discovery byte 23 non-zero and its start lines in the log, not by a version string: 0105 addendum of 2026-12-07), and written as the unit's calibration set (A1.12). Values the same for every unit come with
the build (0094 (b)).

| Value | What it gates | Protocol |
|-------|---------------|----------|
| The unkeyed RF-path checks: the TX filter bit per band and the relay settle times, with `RF_PATH_TEST` (0125) in the measurement build, no RF | the measurement build's provisional P-RF-1 to P-RF-3 (0123): no keyed step of any protocol before them | 0.7 |
| P-RX-2, the FPGA configuration frame (from factory calibration, 0060), and the FPGA bus timing ([HIS] HIS 80, F4-Q1) | DDC0: no reception at all until set and confirmed by T-B6-28 (B6.1); also the freeze rule | 1 |
| P-SEN-1, detector laws and constants | the power and supply readings; the freeze rule | 2 |
| P-SEN-2, read rates, response and detection times, and the plausible range of raw words per sensor (0137) | the reaction times of Table A3-2 and its sensor-plausibility row (missing, out of range, stuck); the freeze rule | 3 |
| P-SEN-3, RF while not keyed; P-RF-3, the RF-gone bound (`P_rf_off`, and the decay bound `t_rf_off` in both modes, 0116) | the relay sequence and the key latency (`t_rf_off` + `t_settle` ≤ 97.75 ms, B10.5; 0153); the freeze rule | 4 |
| P-PWR-2, limit values per band (the 50 MHz entry, 0079, 0087) | the built-in limits; the freeze rule | 5 |
| P-PWR-5 (bias) and P-PWR-1 (drive to power, per band or one mapping; power must not fall as drive rises, a flat top allowed, else 48, 0136) | the first keyed step; the drive cap (0085); the freeze rule | 6 |
| P-RF-1, P-RF-2, P-RF-4, P-RF-5; P-TX-1; P-ATU-1 (a board value, 0122); P-ANT-1; P-SEN-4, P-SEN-6; P-TIM | the RF path in transmit; filters, ATU (bypassed, `ATU_STATE` 5 until set, 0032), antenna (not selectable until set) | per the radio checks the HIS names (`analysis/his-questions-transmit-2026-11-30.md`) |
| P-SYS-9, the persist block over a reset | the fault counters over a reset (T-A3-60); the freeze rule | radio check of HIS 90 |
| P-NET-1, the SPI clock that works | 384 ksps (about 17 MHz seen; about 50 MHz needed); a faster clock raises `ddc0_keyed_max`, the DDC0 rate that runs while keyed beside a DUC stream (0142) | throughput run |

Before any of it: drill F1 (P-SYS-5) before the first flash, and P-SYS-1 shown, or a mitigation
decided, before the first key (0093).

## 4. Known limits

### 4.1 On every unit until measured

- Transmit locked, DDC0 not offered, ATU bypassed, antenna not selectable, 384 ksps not offered:
  section 3. Transmit stays locked after the stored set is complete, until a build holds the board
  values of the freeze rule, P-TX-1 and P-SYS-9, and keying waits for the key sequence (section 1). After P-RX-2, reception depends on P-RF-1 and P-RF-5: a weak or silent DDC0 is
  possible and is not an error.
- While keyed beside a DUC I&Q stream, DDC0 pauses at every rate until record `ddc0_keyed_max`
  is set: 0 in every build but the emulator keying and DDC0 build (which carries 48 as its value
  under test, Annex P) until a run on that build shows DDC0 at 48 ksps beside a keyed DUC stream
  without loss, and the DUC without underflow, then 48 (B4.8, B10.7; 0142, 0145). 0145's slot is
  built (section 4.4), but the firmware's own model shows DDC0 at 48 ksps keyed beside a DUC
  stream at 192 ksps not yet keeping up at its target costs (T-B10-58's second half), so the run
  that sets 48 has not passed; it waits on lower per-packet costs, since the core clock stays at
  64 MHz for r1.0 (0149 (a1)). r1.0 ships with `ddc0_keyed_max` 0 unless that run passes (0152
  (i), ON8ST 2026-12-25): a host that keys beside its own DUC stream gets no DDC0 while keyed,
  shown as reason 15. The keyed DUC stream at 192 ksps gets its margin from firmware cost work
  (0152 (a)); that left 0.3 % on the count at 660a2a4e, under 10 %, so status comes every 2 ms
  while keyed beside a DUC stream instead of 1 ms (0152 (b1), decided conditionally by ON8ST and
  applied on 2026-12-26; Annex X1 D37); keyed with the radio's own CW, the tune carrier or no DUC
  stream it stays 1 ms. The basis is the emulator count, a floor for the radio; HIS-14 and HIS-18
  keep their radio check. In the
  counted emulator run of 2026-12-20 (section 4.4) the keyed DUC stream at 192 ksps was nearly
  clean, with underflow in 6 of 1761 status packets on the proving run.
- Whether the drive and bias at VrefL (PB14 low), the first step of 0147's backstop and of an RF
  off that keeps failing (0131), end RF, and whether a processor reset alone clears the FPGA's
  transmit enable, are a radio check ([HIS] HIS 90 row KH1); the backstop's bound on the time to
  the reset holds either way (A3.6 "Stall while keyed", A3.9a item 1c).

- **Unkeyed relays not in the receive frequency's state (RX filters on the last TX band)**: a known deviation from A3.1b, open until P-RF-1's filter plan (HIS-07). Until P-RF-1 is built in, the image never moves the RF-path relays unkeyed, so after an unkey they keep the last TX band's state, not the one for the receive frequency, and reception on another band goes through the last TX band's filters. Not a keying fault: no relay moves under RF, and the next key's band change settles as any relay move (A3.9a). When P-RF-1 lands, the unkeyed wiring comes for all builds with its own gate review and a rerun of the keying evidence (the gate, 2026-12-27).
- **DDC0 at 192 ksps loses samples** on every unit at the 64 MHz core clock of r1.0: the
  sample-ready service alone needs about 550 µs of each ms there (emulator count on fw/v2-m1
  eec20e76; more on the radio, where the FPGA bus timings are not yet measured), above A3.10's
  500 µs, so the radio sheds about 8 to 17 % of the sample blocks even with nothing else running.
  Each loss is marked and counted: a sequence skip with byte 30 bit [0], and `rx_lost` and
  `rx_late` in `GET_STATS`. 48 and 96 ksps run without loss (96 from eec20e76 on, which the
  release image carries). Use 96 ksps for gap-free reception; a faster core clock is a
  later decision (0149 (a1); Annex X1, D36).
  Beside an armed DUC stream (TX armed, unkeyed, the owner streaming DUC I&Q, so port 1029 is
  read whole, B10.7 item 3) DDC0 at 192 ksps loses about a fifth of its samples: 20.5 to 21.4 %
  on the emulator on three images (fw/v2-m1 660a2a4e, 07d02618, cd323efe; T-B10-55), each loss
  counted and marked (D36). No bound applies there: T-B6-09's 18 % is for DDC0 with no DUC stream
  (T-B10-55, spec 654ad96f); a bound later would be a decision (gate review 405 N1).

### 4.2 What the tests have not shown

From `analysis/m3-evidence.md` and `analysis/m4-evidence.md`. Each item is shown later (on the
emulator or the radio), or accepted as not shown by ON8ST when M3 or M4 closes (0092 item 3, 0109
item 3):

- **The KEY input:** not in r1.0 (0030); the tests run their CWX half.
- **The receiver:** the frequency in use after a DUC0 retune (T-A3-08), on the radio only, with the
  I&Q feed of 0113.
- **Filter time constants and the PA's time course:** a temperature spike shorter than the PA
  filter (T-A3-12, P-SEN-4); forward power still over the bound 200 ms after `REDUCE` (T-A3-02);
  AM and PEP settling (T-B10-06); zero samples during an underflow (T-A3-57, T-B10-32); the
  trailing ramp at a PTT release (T-B10-34).
- **The controller:** an ANT or ATU press on the controller (T-A3-10).
- **A second bench host:** DUC I&Q from another address (T-B10-21); a tune cycle ended by a
  takeover (T-B10-30).
- **Not modelled:** row 13 of Table A3-1, a TX path found not blocked (T-A3-01); a PTT packet that
  crosses the arm confirmation (T-B10-04).
- **Radio only:** the fault counters kept over a reset (T-A3-60, P-SYS-9).
- **Not applicable:** T-B10-01 (ON8ST, 2026-12-05).

Of the M1 to M5 skips tb labelled radio-only, five are bench gaps (a fixture, or TX unlocked) and
two need the radio: for M1 and M5 only T-B3-15's frequency on the air, and T-B11-13's 8 ms and 12 ms
cases in M3 (`analysis/skips-radio-only-check-m1-m5.md`).

### 4.3 Notes for hosts

- A generic P2 host that does not know board type 200 receives only. It cannot transmit, because
  TX needs the arm (0015). It has no constants for this unit and may show wrong power and supply
  values (B9.3).
- On a link below 100 Mbit/s no stream starts. The radio answers with `LINK_STATUS` and
  `STREAM_STATUS`, every stream byte reading 8 (B5.8; 0110).
- The radio takes P2 control (C&C, DUC I&Q and register packets) only from its own subnet
  (B11.15). A host behind a router can find it and use the management channel's identification,
  but cannot open a session or change its address; it needs a bridged link. While the radio is on
  a link-local address, every source on the link counts as inside (0111).
- A host sends all C&C packets of a session from one UDP port. A new port is a new host and takes
  over (A2.2).
- A `CLEAR_CALIBRATION` (outside a session, unarmed) compacts the store and holds the management
  loop for as long as that takes (about 1.33 s on the emulator; fw-m4). Nothing reads the
  management socket meanwhile, so a burst of retransmissions or other requests can overflow it and
  be lost (on the bench the next `GET_CHALLENGE` was dropped 5 times). Retransmit no faster than
  the store's work allows, every 500 ms as A1.4 says, never in a burst; once the work has ended,
  repeats are answered from the stored reply (0069). This is flash work, which B2.3 "Flash work"
  exempts from the figures; no requirement changes.
- Set IP is applied at once, but stored at most once per 60 s, and not while a P2 session runs; a
  reset before the store write starts with the address stored before (B3.9; 0121).
- A radio whose CH394 gives no usable MAC address shows a locally administered one, the same at
  every start (B3.6; 0117).
- The management channel's authentication-failure limit (status 34) is tracked for at least 16
  source addresses. When no entry is free, failures from untracked addresses count together, so
  one host's failures can hold another untracked host at status 34 for 10 s (A1.10; 0135).
- A PA temperature limit T3 (`LIMIT_PA_TEMP`, `SET_CONFIG` tag 10) set at or below T2 or T1
  lowers them in force, so warning and fold-back still come before the unkey. There is no floor;
  do not set T3 below the ambient temperature, or the inhibit holds from the start (Table A3-2;
  0138).
- `LIMIT_SWR` is 1000 × SWR: 1 to 999 are below SWR 1.0 and get `BAD_VALUE`; `SET_CONFIG` tag 9 is
  S2 × 100, and a value below 100 gets status 48 (Tables B8-2, M-3).
- A forward-power `REDUCE` lowers the drive; if the 100 ms value has not come back inside the bound
  for a whole window within 200 ms, the radio unkeys. A later excursion in the same transmission is
  a new `REDUCE` with its own 200 ms. The lowered drive and the reported `REDUCE` (`TX_STATE` bit 2,
  `LIMIT_STATUS`) hold to the next TX request, also after the value is back inside (Table A3-2).
- A `TX_MODE_CLASS` write while keyed unkeys first, inside the radio. On the wire the `TX_STATE`
  push with unkey reason 10 may arrive after the write's answer, within B9.4's bound; do not read
  that order as RF under the new class (A3.9c).
- From the acceptance of a commanded reset until the reset or its status 59, an arm is refused with
  `MAINTENANCE`; over P2 with `IN_FAULT` instead once "RF while not keyed" has tripped (A1.9,
  B10.2 item 3).
- Discovery byte 23 is 0 only on a release; every other build (beta, measurement, emulator test
  builds) shows a non-zero value there (B3.5).
- `LIMIT_FWD_POWER` is refused as looser only above the loosest band's persistent limit; each band
  keeps its own limit in force, and the answer shows the band of DUC0's frequency (A3.4; 0118).
- A persistent C-3 limit of 0 W written for 50 MHz before P-PWR-2 stays in force after a build that
  holds the real 50 MHz value (0079, "Cost"). Set it again after the update.
- A calibration set whose P-RX-2 has bit 2 set in any rate's byte 0 (most likely the FPGA's TX
  enable, [HIS] HIS 80) is refused with 48 and changes nothing; a set stored with it by an earlier
  build leaves P-RX-2 not held, so DDC0 is not offered (`STREAM_STATUS` reason 2), and the start log
  names the entry. Capture P-RX-2 only from frames the factory firmware writes in receive (Annex P
  "P-RX-2 route"; 0146). The P-RX-2 encoding's bytes are unchanged by the correction of 0060: the
  field once named the rate index is frame byte 23 as captured, and an entry's rate is read from
  byte 18 bits 7:6 (Table P-1).
- A `SET_CONFIG` while TX is armed or keyed is refused with 50 and changes nothing, unless it holds
  an item that drops the arm itself (a C-3 limit, a C-1 address or netmask change, a C-7 list that
  closes the arm holder's or a keying client's connection); then the arm drops first and the whole
  request is written (B2.3; A1.9; 0126). Change the default level or the allow-list while unarmed.
- DDC0 loss shows in the sequence numbers (B11.7). Within one run of DDC0, consecutive numbers
  mean contiguous samples. A loss the radio did not intend skips the number and sets High Priority
  status byte 30 bit [0], and `GET_STATS` counts it (`rx_lost`, `rx_late`; 0130). A retune, a rate
  change, a key or an unkey may drop the packet it falls in and skip the number without bit [0],
  but only for the samples its own pause discards while it has stopped the reading. An overflow
  while the reading runs is a loss even when the retune's or the key frame's clear then discards
  it: bit [0] set and counted in `rx_lost` (B11.7). A planned pause counts in neither counter, and
  the first read after it is not late (Table M-6).
  A resume after a stop goes on without a skip, and samples dropped at the stop set no bit [0]
  and count in no counter. No DDC0 packet holds samples of two rates.
- After a stop or the watchdog's standby no stream packet is sent later than 100 ms (B5.4; 0132).
- Periodic packets keep their nominal period as a mean, judged on the wire, each with a cap per
  gap: High Priority status 100 gaps in 100 ms ± 1 % while transmitting, at most 2 ms each, else
  20 gaps in 1 s ± 2 %, at most 55 ms each (B9.4; 0139); fast registers while transmitting at most
  15 ms apart, the 1 s snapshot at most 1.005 s apart, wideband frames at most 55 ms apart, a gap
  that spans a drop under B11.7 not judged (B9.4, B6.10; 0140). Immediate and on-change pushes
  are extra packets.
- Send DUC I&Q packets at least 1 ms apart and never more than two back to back; a host that forms
  its TX signal in blocks should pace them (a send thread with 1 ms minimum spacing). Packets
  beyond these figures may be lost at the network chip; the loss shows in `gap_1029` and as an
  underflow, status byte 30 bit [2] (B10.7 "DUC I&Q bursts"; 0141).
- DDC0 and DUC I&Q share one bus to the network chip (B10.7 "DDC0 beside a DUC stream"; 0142),
  "beside a DUC stream" meaning while the owner's I&Q feeds the DUC (not with the radio's own CW
  or the tune carrier). Keyed, DDC0 above record `ddc0_keyed_max` pauses: its sequence numbers
  skip without byte 30 bit [0], no counter rises, and `STREAM_STATUS` shows DDC0 reason 15.
  At or below it, DDC0 uses only the DUC's slack: the radio gives it a slot ahead of the DUC
  stream only while its DUC FIFO holds at least 5 ms, so reception never causes a DUC underflow.
  Send your I&Q well ahead (10 ms or more) to keep DDC0 running keyed; with less than 5 ms
  ahead, DDC0 pauses after one packet period without a slot: its sequence numbers skip without
  byte 30 bit [0], no counter rises, and `STREAM_STATUS` shows DDC0 reason 17 (I&Q not far enough
  ahead) until the FIFO holds 5 ms again, the unkey or the stream's end (B10.7 item 1; 0145,
  0148).
  Unkeyed, DDC0 has the bus first and DUC packets may be lost, shown only in `gap_1029`; I&Q sent
  with or shortly before the PTT edge may lose its first samples. While DUC I&Q is discarded anyway
  (`tx` bit 4 = 0) the radio may leave port 1029 unread.
- If the radio stops acting on your High Priority packets while keyed (a firmware stall), it
  puts the drive and bias at VrefL and resets; after the restart it is in the fault state with
  `INTERNAL_ERROR` (class 2, cleared only by a reset) logged `keyed-stall`, and `TX_ARM_STATE`
  drop reason 5 `RESET`. It is a firmware defect to report, not your keyed timeout (reason 2)
  (A3.6 "Stall while keyed"; 0147).
- If the time base of the sample-ready work guard stops (DL1; A3.10), the radio enters the fault
  state with `INTERNAL_ERROR` (class 2, cleared only by a reset) logged `dl1-cycle-counter`: TX is
  blocked, DDC0 stops until the reset with its losses in `rx_lost`, and the rest of receive and the
  management channel go on. A radio that idles between interrupts cannot raise it: every span the
  guard judges starts and ends inside one entry of the sample-ready handler, with no sleep of the
  core (WFI or WFE) between, so a time base that stops while the core sleeps is never judged
  (A3.10, spec d16856a9; verified by the image check and the source pin of fw/v2-m4 08fa2302).
  Like `keyed-stall`, it is a fault to report.
- The capability record is version 1.2, `cap_length` 208, with `ddc0_keyed_max` at 0xCF (B4.8;
  0142). A host reads `cap_length` and ignores registers beyond the fields it knows (B4.10).
- While streaming DUC I&Q, send High Priority packets at least 10 ms apart, merging the changes of
  10 ms into one packet; the radio then takes each one out of port 1027 within 10 ms. Keep the
  10 ms until 25 ms after your last DUC I&Q packet; after that the 1 ms figure holds again. A
  stream also ends at once when the owner's I&Q stops feeding the DUC or the owner changes (B2.3
  "Beside a DUC stream"; 0142, 0143).
- A DDC0 rate change or retune while TX is armed or keyed takes effect only when the RF section is
  back in its safe state (the disarm, or an unkey that ends in it), since the receive frame is not
  written outside it. Until then `STREAM_STATUS` shows DDC0 not running with reason 16 and no DDC0
  packet comes; only the newest change is kept, and the resume skips at least one sequence number
  without byte 30 bit [0] and without a count in `rx_lost` (B6.1; 0144). Hosts that arm for a whole
  session lose reception at a VFO move until the disarm.
- `LINK_STATUS` speed 0 means the link is down, for whatever cause; refusal reason 1 covers both a
  link down and a slow link (B5.8). Read the speed before reporting a speed fault.
- The management channel's rate limits apply to every source, a P2 owner's included (A1.10,
  B11.14).
- `GET_STATS` entries after Table M-6 are the firmware's own: they may change or be absent
  between versions; rely only on Table M-6's names.
- One of them, `wdg_gap_max_ms` (the longest time the firmware saw between two refreshes of the
  independent watchdog), reads a lower bound only on the radio: it is read on a time base that
  may stop while the core sleeps between refreshes, so a gap reads short, never long (a high
  reading is real). Never cite it as the refresh
  margin: the bound on a gap is the independent watchdog's own period (at most 2.177 s, A3.10), not
  this reading (the gate's answer of 2026-12-31, after review 605 N1).
- The differences from standard P2 are listed in Annex X1.

### 4.4 The firmware at fw/v2-m1 3683aa56

What changed in the image up to 3683aa56 (2026-12-20; gate review 182, cited by its id), as the
firmware's `CHANGELOG.md` and commits record it. None of it changes what a host sees against the
spec, so there is no host note; where a build behaved outside the spec before, it now follows it.

- **Safety timing under load (A3.10).** On the emulator keying build, keyed beside a DUC stream at
  192 ksps, passes of 48 to 62 ms let the keyed timeout (B10.5) and the reactions of Table A3-2
  come up to about 60 ms late; no release keys, so only that build was affected. Now the safety
  tick runs from any check of port 1027 once 2 ms have passed since it last ran (6e2488be,
  60ba7743), and the limits take a fresh sensor reading at every tick (60ba7743; before, a reading
  was converted only every 10 ms). The firmware's model puts the chain from a threshold crossing to
  the action at about 7.5 ms at most with the emulator's step times, which are lower bounds for the
  radio. T-A3-81 checks it on the emulator; on the radio, T-A3-81 on the radio day is the check.
- **The 1029 read, keyed beside a DUC stream.** Each DUC I&Q datagram's data is read into memory
  by DMA while the processor handles the datagram before it (e69e873d; gate reviews 172 and 174).
  The network chip's receive pointer is then released up to about 0.2 ms later than with a plain
  read, a time for which neither HIS 40 nor the CH394 datasheet gives a bound. The build feature
  `duc-read-blocking` switches back to the plain read. The radio check is
  `docs/ddc0-bring-up.md` section 8 on fw/v2-m1: keyed at 192 ksps for at least a minute, with
  and without the switch back, every datagram's samples intact and no more underflow than without.
  It is the checklist's one keyed check and runs only with its own preconditions: ON8ST's go for
  that session, a dummy load rated for full power (or the HackRF behind the rated 60 dB
  attenuator), low drive and a low-level signal, the limits of Table A3-2 in force, and a keyed
  image only, never an emulator image. If the data is not intact, release images take the switch
  back.
- **0145's slot** for DDC0 keyed beside a DUC stream is built (6dd44fe2), with `ddc0_keyed_max` 0
  in every build but the emulator keying and DDC0 build (section 4.1).
- **The High Priority status packet, unkeyed,** goes from every check of port 1027 once due
  (d65ef6df), so its gaps stay within B9.4's 55 ms also around a long DDC0 catch-up pass after an
  unkey (71 to 77 ms were seen on the emulator before).
- **SHA-256** (management authentication, the stored configuration's id, the update's image check)
  is built in a compact form to save flash (8d74f1fb): the same digests, checked against the
  FIPS 180-2 test vectors; the update's image check takes longer.
- **The counted emulator run** of 2026-12-20 on this image (emulator 535c02bd, tb/v1.1 48b18d20):
  pass 200, fail 2, skip 93, blocked 29, error 1, of 325. Neither fail is evidence against the
  firmware: T-A1-26 failed on the bench's read window (fixed in tb 0a1b587b), and T-A3-13 did not
  reach the radio time under the flood of the full run and is to be rerun alone. Keyed beside a
  DUC stream at 192 ksps the DUC is nearly clean: underflow in 6 of 1761 status packets on the
  proving run. The image since has 0146 and the byte 18 rate index (fw/v2-m1 12d05d7a), counted
  in the run of 2026-12-21 on f7a89436 (`analysis/r1.0-pr-checklist.md` section 4).

### 4.5 The firmware at fw/v2-m1 dedd9601

What changed in the image after 3683aa56 up to dedd9601 (2026-12-22), as fw/v2-m1's commits record
it, for the decisions and readings since 0146. What a host sees of it is in section 4.3 (the
`keyed-stall` fault, DDC0's reason 17); the rest changes timing and cost only.

- **The backstop when the radio stalls while keyed (0147 (b), the gate's KH1).** Built in
  40c3ac76; its check runs on its own 1 ms timer interrupt (TIM6) at the highest priority, above
  every network, DUC and FPGA bus interrupt, the sample-ready (DRDY) service included, on a time
  base that handling cannot hold off (275a61e5; A3.6 "Stall while keyed" as worded in ba97dbad
  and 8eb6a537). The interrupt priority layout is read back at every load roll, not once
  (423ab3e1). Every interrupt the vendored HAL enables is now masked or at its layout priority:
  the EXTI vectors the board does not use masked at start (6d5b7890), every DMA vector at the
  layout's priority and the board's priorities set before interrupts are enabled (dedd9601); gate
  reviews 261 and 268, held by build checks that fail on any interrupt the HAL can enable and the
  board has not covered. Before dedd9601, the HAL had left vectors enabled at the highest
  priority, beside the backstop's timer (the unused EXTI vectors until 6d5b7890, the DMA vectors
  until dedd9601), so the read-back raised `INTERNAL_ERROR` about 2.4 s after start and every arm
  was refused from then on (seen in every keyed emulator run on 78191b7b to 6d5b7890). Not yet shown: the emulator's stall fixture for T-A3-82, and the radio check of
  whether the step to VrefL ends RF ([HIS] HIS 90 row KH1; section 4.1).
- **The sample-ready work guard (DL1; A3.10).** The DRDY service is kept to a fixed budget per
  millisecond; edges past it are shed and the samples lost are unintended losses of B11.7
  (byte 30 bit [0], `rx_lost` and `rx_late`) (69daadda; the board half of the `rx_lost` count
  pinned by a build check in faaee627). It answers the interrupt livelock emu's snapshot showed
  keyed beside a DUC stream, which starved the safety work below it.
- **DDC0's reason 17 (0148 (c)).** Keyed beside a DUC stream with the DUC FIFO below the slot's
  5 ms margin, DDC0 pauses as planned with reason 17 instead of reading samples it cannot send
  (bd24f0e1); emu's keyed profile had put the DRDY service and the FPGA bus at about 35 % of the
  processor for those samples.
- **The CW keyer on TIM7.** Each element edge is now stepped at its own microsecond by a TIM7
  one-shot interrupt at priority 2, below the backstop's timer and the DRDY service, and the
  element output is written there (78191b7b, d0421b5a); before, the keyer stepped in whole
  milliseconds at the 2 ms safety tick, and marks landed up to about 3 ms late (21.0 ms against
  20.0 ± 1.0 in emu's T-B10-43), outside B10.5a item 6's tolerance. With it: the first iambic
  element sent whole once the key sequence has started (dd920ac1; B10.5a item 4 as 6775dca2 words
  it) and the hang delay counted from the last mark's key-off (320e73f8; A3.4d as 44b4ae5d words
  it). The run that shows the tolerance is emu's T-B10-43 to T-B10-46 on the image.
- **DRDY cost levers (0149 (a1)).** fw-m4's levers (iii) and (iv) in eec20e76 (gate review 257):
  the normal take from 449 to 384 instructions plus 86 a sample a DRDY, so 96 ksps runs without
  loss at the DRDY tolerance and 192 ksps sheds about 8 to 17 % (section 4.1).
- **The bus held across flash work (B2.3).** With the FPGA bus gate open, STB and CMD are held
  low over each erase and each word program, any cycle ended first; with it closed nothing is
  driven (8b798c0d, gate review 248). In a release the gate stays closed, so the hold does
  nothing there.
- **The threshold-mode keying build (0150 (a)), test-only.** A fourth emulator test build, the
  keying build with tb's simulated P-RF-3 in mode 0 (`P_rf_off` 1000 mW, `t_rf_off` 30 ms), so
  that the A1.9 rows with forward power held or decaying (T-A1-36, -37, -41, -49) run against
  the firmware; never a product image (Annex P "Emulator test builds"). Not built yet at
  dedd9601.
- **Flash.** The release image's slot A is 228972 of 262144 bytes (87.3 %) at dedd9601 (fw's
  reproducible build; the image's own line may differ by a few tens of bytes for the commit id in
  its header). The rule openg7250 keeps for fw/v2-m1: every commit adds at most 1 KB, with its
  figure in the commit text; more only as a coordinator's exception, of which one was taken:
  78191b7b, the TIM7 keyer, +1312 bytes (the mechanism itself; the alternatives measured were
  larger). The release image's slot A stays below 88 % (230686 bytes). Since that exception, with
  about 1.7 KB left below 88 % (1714 bytes at dedd9601), every commit is flash-neutral or saves.

### 4.6 The emulator's test-method limits

Limits of the emulator and the bench, found while reading the runs of 2026-12-27 (emu, tb, fw-m4,
relayed by the openg7250 session). They are how the test sees the firmware, not facts about the
firmware or the radio; a radio-day reader should not take a figure below as the radio's. No
requirement changes.

- **The bench's keepalive delivery lag.** The host's datagrams can reach the emulator late, in
  shifted bursts (18.8 to 107 ms seen on the last keepalives before a stop). A time taken from
  the bench's send is then earlier than the radio's arrival. T-A3-81 (a) and T-B3-36 are judged
  from the radio's arrival (the last datagram taken into the socket; B10.5, spec c2232be0; tb/v1.1
  e7d50bef).
- **Pin events are store-exact only on the ports the emulator hooks.** Elsewhere a sampler reads
  the pins every 50 µs, so two changes inside one sample period show in either order. Order is
  judged by the write sequence only where the port is store-exact.
- **No traced RF-off write on the emulator keying build's FPGA bus.** The FPGA write that turns
  RF off is a no-op there, so RF off is referenced to the drive DAC's 0, which comes just before
  it (20 to 50 µs before it in a release): a lower bound on RF off's time.
- **The net log's ring.** It keeps the first and the last 100000 entries of a run; a long run's
  middle is not in it.

## 5. Install and restore

### 5.1 First install (stock to r1.0)

1. **Before the first flash:** drill F1 must have shown that the vendor bootloader starts an image
   of this firmware, and that the vendor path can put the stock firmware back into an empty
   application area (P-SYS-5; HIS-19).
2. **Keep the stock image yourself.** This project ships no stock image (A1.8a item 10).
3. **Install through the controller,** using the vendor's documented update path ([HIS] HIS 15),
   with the r1.0 image in the form that path accepts (A1.8a item 9).
4. **Set the management secret** with g7250ctl at once. After the first install the radio has no
   secret; a first-secret window of 300 s of uptime opens once the network is up, and a restart
   before it has run out opens a fresh one (A1.10). Anyone on the LAN during the window can claim
   the radio (0008).
5. **Check:** discovery shows board type 200; identification shows the firmware version and no
   calibration set; the record shows `tx` bit 4 = 0.

### 5.2 Calibration (once per unit)

The unit's values are measured (section 3) and written with `SET_CALIBRATION` (A1.12). A
P-PWR-1 whose forward power falls as drive rises is refused with 48 and changes nothing (0136).
From the next session, `tx` bit 4 is 1 if the set holds every unit value of the freeze rule and
the build holds its board values, P-TX-1 and P-SYS-9 (A1.12 item 3; 0094; 0115 (a)); with a
build that does not, bit 4 stays 0 (section 1). **Read the set (`GET_CALIBRATION`) and keep a copy:** a return to stock loses it (A1.12
item 2).

### 5.3 Updates (r1.0 to a later image)

Over the management channel with g7250ctl, no controller (A1.8; 0025):
- send the package for the slot that is **not** running (0071); a package for the running slot
  gets 63 and nothing is written. `IDENTIFY` tag 23 names the running slot;
- the image is checked (hardware id, CRC-32 per block, SHA-256), then starts as a trial; until it
  confirms itself (0044) every arm is refused with `MAINTENANCE` (B10.2 item 3), and a trial that is
  not confirmed rolls back;
- an older image needs the downgrade flag; an update is refused while TX is armed or keyed.

The configuration, the calibration set and the management secret are kept; no new first-secret
window opens (A1.10).

### 5.4 Return to stock

- **Through the controller only** in r1.0 (0114 (b); A1.8a item 3 names it): a foreign
  `UPDATE_BEGIN` gets 56 whether F1 has passed or not. The installer stays specified for a later
  release.
- The vendor's update path stays intact: r1.0 never writes the vendor bootloader or the option
  bytes (A1.8a item 1).
- Read and keep the calibration set first (A1.12 item 2). A later re-install of r1.0 goes through
  the controller again and may reset the persistent C-3 limits (Table A1-4; 0072).

## 6. Open before r1.0 is released

The full list, with what "done" means for each item, is `analysis/r1.0-pr-checklist.md`.

- The spec version r1.0 names: 1.2, a tag on spec/draft cut just before the PR with 0122–0158 in
  its version note (ON8ST, 2026-12-26; draft `analysis/spec-1.2-version-note-draft.md`); the tag
  waits for ON8ST's separate go.
- The keyed DUC stream at 192 ksps within port 1029's 2 ms bound on the 64 MHz core: fw-m4's
  cost work (0152 (a)); not met on fw-m4's reading of dedd9601. Cut 0 is on fw/v2-m1 (52fd8237,
  the SWR register's square root in u64 and the registers built only for the published reading,
  which also removes a latent hazard on the radio with reflected power; about 800 bytes less
  flash). Since then fw/v2-m1 09eb8f02 (gate reviews 315 to 320 and 329) adds six more cuts of 0152 (a), each giving the same results by fw's commits: T2, the PA-temperature filter's step in u64 (3d09f985); T3, the crest factor's division in u64 (fae41eae); T4, PowerLaw's quotient exact by shift and subtract (dceebf43); S3, every CH394 transaction of 64 bytes or less as one lean transfer, the keyed status packet's among them (838355c4); S5, the status packet and the limit step taking the published reading as it stands, never older than the 10 ms read period plus one tick as B9.4 has it (6605ef21); T6, one forward-power window update per millisecond (09eb8f02). fw-m4's static estimate on our own image for these cuts, made before they were written (T2 to T6, S3 and S5; T5 deferred until the count), is about 4.7 % of the keyed second that can be counted (6 to 7 % with HIS 40 and the ADC reading started a tick earlier, itself a spec question). The count of the image set at fw/v2-m1 660a2a4e (emulator fw-660a2a4-kd, timed bus; tb 3a643810) measures 0.3 % margin (fw-m4's earlier 5 % withdrawn), under 10 %, so (b1) applies: 2 ms status while keyed beside a DUC stream (0152, applied 2026-12-26; basis the emulator count, a floor for the radio; HIS-14 and HIS-18 keep their radio check); (b1) is expected to free about 53 ms a second, about 5.6 % margin with it, and, by ON8ST's decision of 2026-12-26 (gate review 347 F1), with the step-bound firmware item under (a): the long keyed steps (the `GET_STATS` answer, 4 to 6 ms, and a console print) made short so that port 1029 is served in between, measured by no `gap_1029` rise while keyed on the emulator's rerun; (b2) returns to ON8ST only if both together still leave `gap_1029` rising; fw builds the period switch and that fix, then T-B9-01, T-B10-54 and T-B10-55 keyed are rerun. Both are built: (b1) in fw/v2-m1 1d566f99 and the step bound in 4822f093 (gate reviews 358 and 362), their reruns pending. DDC0 at 48 keyed (T-B10-55's
  second half, T-B10-58) is not needed for r1.0 (0152 (i)).
- The board values of the freeze rule, fixed by a spec change and built in (0094 item 3), and
  P-TX-1 and P-SYS-9 held by the build (A1.12 item 3); without them no build sets `tx` bit 4.
- The firmware's run-time TX path and key sequence: built in fw/v2-m1 as far as the facts allow,
  keyed only in the emulator keying build; in a release or measurement build the key sequence
  takes no step until the HIS key-sequence facts and the pin facts are complete, and the bias
  stays 0 until P-PWR-5 (`analysis/r1.0-pr-checklist.md` section 2, S2;
  `analysis/m4-firmware-tx-path.md`); then M3 and M4 closed as 0092 and 0109 say (ON8ST).
- The counted emulator rerun after the dedd9601 count. That count's image findings are fixed on
  fw/v2-m1 after dedd9601 (openg7250's fixes (1) to (5)): the relays wait until SEND is released
  at an unkey (8076a607; T-A3-76, A3.9a items 1 and 4), a key that fails on the board at its key
  reports unkey reason 5 (f2d99291; T-A3-79), a latched first dot sent whole (2927adea; T-B10-51),
  armed and unkeyed beside a DUC stream DDC0 keeps the bus first (dbaae19c, tests only; B10.7
  item 2), and keyed every check of port 1027 is a status check too (6185106c; T-B9-01); also
  the keyed-stall backstop no longer trips in the firmware's own wait for RF gone (68872e55;
  T-A1-30, T-A1-35; 0147 (b)). The bench's fixes from the same count are on tb/v1.1 (c872817a,
  bce46b76). Since then fw/v2-m1 9028cc17 starts the keyed interval beside a DUC stream at the key
  sequence's first step (spec db509927; DDC0's reason-15 pause and port 1029's lead start there),
  with chain A written only after the three SEND candidates, checked at build (A3.6 after Table
  A3-6b); gate reviews 311 and 312. The reruns on 6185106c so far, as fw's and the bench's terms allow (openg7250, 2026-12-25): T-B6-09 passes on the DDC0 build (dd), and armed on the keying and DDC0 build (kd) waits on its rerun with tb/v1.1 a3ab9df5; T-A1-30 passes; T-A3-79 passes with its drive-change case triggered by the host's drive level (spec 258129ae) at tb/v1.1 6ca86893; T-B10-51's break-in case was still an image finding there, fixed since in fw/v2-m1 660a2a4e (gate review 333: an iambic CWX press held through the relays' `t_settle` and released inside the key sequence is sent whole, B10.5a items 4 and 6), judged in the count at 660a2a4e. The counted rerun as a whole is pending; no other row of it is claimed; until it, T-A3-76's relay order is a
  likely image finding on dedd9601 under rerun. fw/v2-m1 is at 660a2a4e since (the 0152 (a) cuts above, and T-B10-51's break-in fix); the
  image set at 660a2a4e, its measurement image gate-cleared (review 334), was counted for 0152's
  margin: 0.3 %, so (b1) applies (above). The count of the image set at fw/v2-m1 660a2a4e (2026-12-26; emulator 83699d52, tb/v1.1 3a643810, b75a0ded for the quiet timing rows): 320 results, pass 245, fail 9, skip 42, blocked 22, error 2 (the run before, on dedd9601: pass 237, fail 18, skip 40, blocked 24, error 4). Its fails, in the bench's terms: T-B6-09, at 48 ksps without transmit two small gaps in 403 packets; T-B6-29, a retune raised `rx_lost` and `rx_late` by 1 each; T-A3-75 and T-A3-76, at the unkey a relay moved in the same step as the transmit release; T-A3-79, no `TX_STATE` report when a drive write fails at the key; T-A3-81, the keyed timeout up to 25 ms late in 1 of 100 trials; T-B11-17 and T-B11-18, receive statistics (emu's look: the first read after a DDC0 start counted as late, no late read by spec 19d16964); T-B10-55, the receive stream lost 20.5 % around a key and resume beside a transmit stream, against 18 %. Its errors: T-B3-36, not evidence against the firmware (the emulator shifted datagram delivery by up to 28 ms in a burst); T-B10-58, not judged, a bench pacing fault being fixed. Since then fw/v2-m1 is at 371fe598 (gate reviews 358, 362 and 366, cited by their ids only): (b1), status every 2 ms while keyed beside a DUC stream (1d566f99; B9.4, Annex X1 D37); the step bound, port 1029 read between the parts of a management request and of the console's load line (4822f093; 0152 (a)); chain A's output enable PA10 off last at the unkey's T/R step, after the T/R lines are back at RX (cd9a22ac; T-A3-75, T-A3-76); a key that failed at its key keeps its mark until the board's next fault check, so the drop reports unkey reason 5 and `TX_STATE` is pushed (3c7efd6e; T-A3-79); the keyed timeout counted from the High Priority packet's arrival, stamped at the check that finds it held, port 1027 asked before it acts (f3857a77; B10.5, spec c2232be0 to 89400955; T-A3-81); and a flash saving (371fe598; slot A 224684 bytes, 85.7 %). The reruns on f3857a77 are pending; no result of them is claimed. Since then, on fw/v2-m4 from 07d02618 (07d02618 itself, the safety tick due at a pending unkey's RF-gone time, gate review 378): ae240c9c, a test that every unkey entry returns the RF path through the one unkey sequence, SEND before PA10 before chain A (tests only; gate review 385); 90edbd24, the safe state's head PB14, PF4, PF6, PC7, PH11, then PA10 and PH10, so the unexpected stop and every reassert write the three T/R lines before PA10 in a later write (spec 11402423; gate review 387); gate-cleared in review 389 (fw/v2-m1 at 19d23008): bc0f9e93 (the order test over Table A3-2's SWR `UNKEY` and the CWX cap too, tests only), 253cc532 (a temporary measurement of a management request's three parts keyed beside a DUC stream, to be reverted) and 19d23008 (the console's copy into its ring in 32-byte chunks, for T-B11-18's two late services). emu's reruns on 07d02618, not counted: T-B11-18 passes its stop and restart (the stale-edge question closed by spec 19d16964, no firmware fix needed); T-B10-55 still fails on the keyed port-1029 gap, its measurement under way. No result of these is claimed as counted. Since then fw/v2-m1 is at cd323efe (gate review 394): 13777f6f, a key through the relays settles once, from the last relay command, the key sequence starting as soon as the band relays are commanded to its TX state (A3.9a items 2, 3 and 3a; T-A3-76 at 07d02618); 306f8e5d, no relay frame (chain A's) while the unkey waits for RF gone, and a session end keeps the frame the board holds; cd323efe, its tests over every keyed session end (run 0, watchdog, link down, rediscovery, maintenance, session changed, takeover; tests only); c306d78f, the boot stage's safety doc (clippy). 306f8e5d fixes a fault emu found in the traces of 660a2a4e and dedd9601: at a keyed session end chain A's T/R bit was released 0.3 to 1.4 ms after RF off, while SEND was still asserted and PA10 low (chain A's outputs enabled), so the relay word moved before RF gone (T-A1-35, T-A3-13, T-B10-13, T-B10-43, T-B10-45, T-B11-13, T-B5-13 and T-A3-81's last trial; root: the session end's rebuild re-sent the relays' frame). **The counted image 660a2a4e carries that fault**; its count's results stand as recorded, the rows above included, but no image before 306f8e5d keeps the relays still until RF gone at a keyed session end. emu's reruns on the cd323efe set, not counted: T-A3-76 keys 1001 of 1001 retunes in its window, its unkey order store-exact in 1001 of 1001 with no chain A change before RF gone (the bands covered, 894 of 1000, under study by tb); T-B11-18 shows one extra `rx_late` in each of 3 short runs, traced to a 1444-byte datagram copy holding the DRDY service off about 42 µs (fw-m4 on it); T-B10-55 still fails on its 192 ksps half, DDC0 losing 21.0 % against 18 %; at 48 ksps the keyed part lost 0 to 3 datagrams of port 1029 as on 07d02618, the keyed management parts each under 1 ms, and the rest of the 48 ksps losses (`gap_1029` +155) fall in the 60 ms after the host's unkey, under DDC0's catch-up with the bus first, lawful unkeyed (B10.7 item 2; fw-m4's reading of emu's file). No result of these is claimed as counted. Since then, T-A3-81 (a) on the emulator is judged from the last datagram taken into port 1027, the radio's arrival (B10.5, spec c2232be0; tb/v1.1 e7d50bef, gate review 419): on 07d02618 its 37 covered trials at `KEYED_TIMEOUT` 500 ms unkey 500.25 to 502.09 ms after it, and the bench's delivery lag of 18.8 to 40.0 ms explains the earlier 534 ms. T-B11-18's two extra `rx_late` on the cd323efe set are two single missed grid points with the core in or just past the executor's idle wait at the edge; emu's self-check shows the model's WFE wake itself is prompt (40000 of 40000 on the DRDY edge, none late); the cause is under study (the image's path between wake and read, or the emulator); fw-m4: on the radio a CSleep wake takes under 0.5 µs. Nothing of this is claimed as counted. Since then fw/v2-m1 is at 63ed54e0: 0153 (a) built (3174ca94 and 9c7c45fe, gate review 441; ad40e16e, gate review 447); the T-B10-51 fix 08e38ede (gate review 462): an iambic CWX press whose band change the key sequence settles is latched as the first element only once that settle has ended with it held, so a dot released inside it forms no element and no RF (spec 9308a1ad); and the TX lock audit's section 14 (63ed54e0, gate review 464). g7250ctl follows 0153 in ctl/mit-m4 e164ca1f (gate review 442); tb/v1.1 f8354737 judges T-B10-51 case 2's repeats over the planned ones. The image set at 08e38ede (gate review 463) is the next keying candidate, pending its j5 runs, T-B10-51 a hundred times and a count of the keying rows; no result of it is claimed. The counted run on the image set at fw/v2-m1 0cec9687 (2026-12-27; emu's rows file `0cec9687-count-rows.md`): 320 results, pass 248, fail 7, skip 41, blocked 22, error 2 (660a2a4e: pass 245, fail 9, skip 42, blocked 22, error 2). Better since 660a2a4e: T-A3-75, T-A3-76, T-A3-79, T-A3-81, T-B11-17 and T-B3-36. New: T-B10-51 fails (the keying fault from 13777f6f, fixed in 08e38ede); T-A1-26 and T-B9-01 fail under load; T-A3-13 is an error (a request timeout, raised in tb since). As before: T-B11-18, T-B6-29, T-B6-09 and T-B10-55 fail, T-B10-58 an error. 0cec9687 gets no radio go: ON8ST's condition (no new keying faults) is not met. The next keying candidate is now the image set at fw/v2-m1 73a8d45a (gate review 490, emulator only; with the console fix, gate review 483), not 08e38ede; 08e38ede and 0cec9687 never key.
- Drill F1 before the first flash; P-SYS-1 before the first key (0093); the measurement days
  (section 3).
- The licence: decided 2026-12-24, MIT for everything in OpenG7250 (0151). Changed on their
  branches: the spec (spec/draft), the firmware (fw/v2-m1 95e781b2), the model and bench (tb/v1.1,
  no GPL statement left under `testbench/` or `product/refmodel/`), and g7250ctl on ctl/mit-m4
  4bb0cd62 by fw-m4 (gate review 356; its own `LICENSE`, MIT), not yet on ctl/main. Packages
  carry the MIT text and the linked crates' licence files.
- No radio keying with any image for now. **Every image to date may never key a radio**: since
  gate review 453 the T-B10-51 fail of the count on 0cec9687 (a CW dot released inside A3.9a item
  3's wait gave a mark and RF) is placed as a firmware fault from fw/v2-m1 13777f6f (one settle),
  in 0cec9687 and ad40e16e, and the radio-keying clearance of 0cec9687's release images (gate
  review 440) is withdrawn; 08e38ede and 0cec9687 never key either. The next keying candidate is
  the image set at fw/v2-m1 73a8d45a (gate review 490, cleared for the emulator only; it carries the
  console fix, gate review 483), judged on the j5 list plus T-B10-51 a hundred times and a count of
  the keying rows (B10.5a "First element of a transmission", spec 9308a1ad), then the gate's
  clearance for radio keying and ON8ST's go (`analysis/r1.0-pr-checklist.md` section 5; gate
  review 454 N1). Before that: **the counted image 660a2a4e and every image before
  fw/v2-m1 306f8e5d may never key a radio**: they can release chain A's T/R bit under RF at a keyed
  session end (above). Only images from 306f8e5d on may key, in practice from the image set at
  cd323efe on (which also carries 90edbd24 and 07d02618), and those only once emu's rerun on the
  cd323efe set shows no chain A change before RF gone and tb's h5 check is in (widened by
  openg7250, 2026-12-27, from "an image from cd9a22ac on"; gate review 404 N1). Lifting the stop frees such an image only as far as this stop goes: each image set used to key a radio must still be gate-cleared for radio keying, and every set since 07d02618 is cleared for the emulator only (gate reviews 381 and 397; gate review 406 N1). emu's T-A3-76 rerun on the
  cd323efe set shows no chain A change before RF gone in its 1001 unkeys. tb's h5 check is in
  (tb/v1.1 f9e4cdeb, gate review 399, with ec22def5 and 6f7ffafb, gate review 400, and ec78e14d,
  gate review 401); the stop now waits only on emu's write-logged rerun of the seven session-end
  rows and T-A3-81 on the cd323efe set (the gate's i4). Before that, emu found T-A3-81's unkeys (keyed timeout, limit, trial end) on f3857a77 releasing
  SEND after PA10, often after chain A, in 83 to 87 of 100 trials, against A3.9a item 4 (RF gone,
  SEND released, then the relays and chain A); the TX lock audit's section 13 is reopened
  (`analysis/r1.0-pr-checklist.md` section 5; the gate, 2026-12-27). emu since: the interleaving
  may be its trace sampler's (only port A hooked without `rf.log`); a rerun with `rf.log` settles
  the image's order. fw/v2-m4 ae240c9c (gate review 385) tests every unkey entry's order, and
  90edbd24 (gate review 387) puts the three T/R lines before PA10 in the safe state, both on
  fw/v2-m1 since 90edbd24 (now at cd323efe); the audit's correction is still to come.
- The radio checks of section 4.4: T-A3-81 on the radio day, and the overlapped DUC I&Q read
  (`docs/ddc0-bring-up.md` section 8 on the firmware branch), which decides whether release images
  keep it or take `duc-read-blocking`.
- The go for the PR to `main` (ON8ST).
