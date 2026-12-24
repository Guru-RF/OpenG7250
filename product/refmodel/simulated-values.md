# Simulated Annex P values of the reference model

Placeholders the reference model uses where Annex P's values are pending hardware. They only decode and stay inside
every rule a decoder applies (orders, the bounds of B10.5 and A3.9a). None is a unit's value and none comes from the
HIS. This is the table shared with the emulator-only keying build (0129); fw-m3's build values were checked against
it (10 Dec 2026). Paths are under `src/`. The code is the source: when a value changes there, change it here.

## Calibration-set values (Tables P-2, P-3, P-4; `encodings::simulated`)

| Name | Value | Unit | Source |
|---|---|---|---|
| P-SEN-1 | PEP without envelope, coupler on the PA side, signals forward, reverse and supply (mask 0b1011), N 4095, supply c 3.3 V; one set, c = 1.2, 50, 1.1, 50, 0, 0 (10^-6) | Table P-2 | encodings.rs:197 |
| P-PWR-2 | S1 2.000, S2 3.000; P_min 1 W; T1 50, T2 60, T3 70, T4 80 degC, hysteresis 5 degC; supply UNKEY 10.5 V, REDUCE 11.73 V, over-voltage 15.87 V; P_swr 50 W, P_temp 50 W; P_ssb_mean 25 W; 50 MHz maximum 90 W | x1000, mW, m degC, mV | encodings.rs:209 |
| P-RF-2 | t_settle 20 ms; re-command allowed (1) | us | encodings.rs:212; rfpath.rs:19 |
| P-RF-3 | mode 1 (guard time), 0, t_rf_off 30 ms; P_rf_off 1 W | us, mW | encodings.rs:213; rfpath.rs:20-21 |
| P-PWR-1 | one set, kind 2 index 0: drive 0 to 0 W, drive 255 to 150 W | mW | encodings.rs:214; pa.rs:23 |
| P-PWR-3 | margin 5.0 % (bytes 0, 50) | 0.1 % | encodings.rs:215 |
| P-PWR-4 | flag 0 (Table A3-2's times suffice), time 0 | us | encodings.rs:216 |
| P-PWR-5 | bias codes 1, 2, 3 (u16 each) | code | encodings.rs:217 |
| P-SEN-2 | one sensor, kind 2 (PA temperature) index 0: 1000, 2000, 5 | Table P-4 | encodings.rs:218 |
| P-SEN-3 | RF-not-keyed threshold 500 mW, t_blank 10 ms, gap 5 ms | mW, us | encodings.rs:219; safety.rs:36-37 |
| P-SEN-4 | temperature filter 5 s | ms | encodings.rs:220 |
| P-SEN-5 | two receive ranges, 0.5-30 MHz and 50-54 MHz, full scale -10.00 dBm each | Hz, 0.01 dBm | encodings.rs:222 |
| P-TIM-1 | DUC-to-coupler delay 10 ns | ns | encodings.rs:224 |
| P-TIM-2 | FIFO 9600 samples while keyed; underrun 75 ms | samples, us | encodings.rs:225; duc.rs:20, 26 |
| P-SEN-6 | one sensor, kind 2 index 0, linear law: offset -50 degC, 50 m degC per count | m degC, 10^-6 m degC per count | encodings.rs:228 |
| P-RX-2 | flags 0, tuning-word offset 1, the other tuning word 0, the word at offset 19 0, rate indexes 0-2 (byte 0 and bytes 9-18 zero); the bench's simulated_prx2() is the same value | Table P-1 frame | prx2.rs:30 |

## Board values the build holds, and placeholders without an encoding

| Name | Value | Unit | Source |
|---|---|---|---|
| P-RF-1 | each `tx_band` entry of Table A3-0 is its own relay state; outside them the widest receive segment | - | rfpath.rs:25; cap.rs:18 (TX_BANDS, 10 ranges) |
| P-RF-4 | held by the build (`regmap_groups` bit 6 always set); attenuator steps 0, 10, 20 dB, start 0 dB; High Priority byte 1443 to the nearest step, the higher one on a tie | dB | cap.rs:33-36; radio.rs:174 (FE_STEPS_DB), 920, 1866-1867 |
| P-ANT-1 | held by the build (`holds()` is true for every board id), no encoding; default antenna 1, valid 1..2; the default again at every start and for another host (0099, 0100) | antenna index, 1-based | radio.rs:917, 2533, 3432-3446, 3839 |
| P-ATU-1 | tune power 10 W; tune time 11 s (the manual's 10 s plus 1 s); held by the build (`--build-patu1`, on by default; 0122) | mW, s | pa.rs:29; radio.rs:178-179, 218 |
| P-RF-5, P-TX-1, P-SYS-9 | no simulated value (no encoding) | - | encodings.rs:191-192 |

## Built-in and Table A3-2 starting values

| Name | Value | Unit | Source |
|---|---|---|---|
| supply limits | REDUCE (low) 11.73 V and high 15.87 V (13.8 V -15 % and +15 %), UNKEY 10.5 V; supply OK after 2 s inside the range | mV, us | safety.rs:24-41 |
| current, faults | current maximum 23 A; FAULT_CLEAR hold-off 10 s; three SWR trips within 10 s | mA, us | safety.rs:24-41 |
| built-in limits | S2 3.000, T3 70 degC | x1000, m degC | radio.rs:259-260 |
| sensor conversion | 12-bit raw x scale + offset: forward 50 mW per count, reverse 50 mW per count, PA temperature 50 m degC per count from -50 degC, supply 5 mV per count, current 10 mA per count | - | safety.rs:81 (SIM_CONV; the endpoint's model.sensor_conv) |

Pin facts and the chain A bits are not modelled: the model has no pins and no chain A word, so those come only from
the HIS. The bench takes rf.log's `relay_word` as the raw word and does not map its bits (P-RF-1 pending).

MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.
