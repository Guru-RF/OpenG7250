# HIS gate review 440: the j5 runs on the 0cec9687 set, for radio keying

Verdict: **CLEARED FOR RADIO KEYING**, the 0cec9687 **release images**, on the radio bench only. No findings.
- Every item of the j5 list holds on this set, and j1 to j4 hold on it.
- Keying still needs **ON8ST's go for this set** (j6, as ON8ST decided on 2026-12-27). That go is ON8ST's, not the gate's.
- One correction to my 429, and two notes, below.

## What is cleared, and what is not
- **Cleared for keying.** The 0cec9687 release images: the repro folder, by its SHA256SUMS of 26 files, recomputed in 429 and identical to the measurement job's release check. Only on the radio bench under its rules:
  - the HackRF behind the 60 dB, 100 W attenuator, and the 100 W dummy load;
  - no antenna;
  - the least power needed, with 100 W only for high-power measurements.
- **Never on a radio:** the emu-keys, emu-ddc0 and emu-keys-ddc0 images, as their BUILD.txt says.
- **Correction to 429.** I wrote that the measurement images never go on a radio. That is wrong. The measurement build is flashed to the radio over SWD, the running slot only, as its BUILD.txt and the radio-day checklist say (steps 3b, 3c and 4). It is never a release.
  - 0cec9687's measurement image carries no RF-path values, so its keying is **not** cleared here.
  - The keying measurement build of radio-day step 3c (3b's values and the HIS pin facts built in) is a new image set. It needs its own set check and its own keying clearance.
- **Any later set is a new set**, including the 0153 set. It needs its own radio-keying clearance. 0cec9687 predates 0153 and is judged on the rules it was built to (433 F2's item).
- **Still never key:** 660a2a4e and every image before 306f8e5d.
- **In practice,** a release image keys nothing while a HIS fact or board value it needs is missing (SAFETY.md, the key sequence's fact check). This clearance permits keying when the image can key, under ON8ST's go. It does not make the image key.

## The evidence, checked by me
In emu's .private split7/j5-0cec9687-eb91dab3, with tb eb91dab3 and emulator 3b7dee50, not counted:
- **The images run are the cleared set.** emu's SHA256SUMS-ek, -kd, -dd and -ms hold the same 8 hashes each as the set's EMU-SHA256SUMS (429), listed in another order. The README names the runs and their rgate ids.
- **Items (1) and (6):** the set was cleared in 429, and the logs are kept as above.
- **Item (2), the full T-A3-81 on 0cec9687-emu-keys** (j5a81.out, my5a13v5, DONE code 0, store hooks, key.log kept): `PRODUCT RUN pass=1 fail=0`, every check ok.
  - The unkey order by seq, SEND before PA10 before chain A, held 100 of 100 in each of the four hundreds, 400 of 400, with no PA10 or chain A before RF gone.
  - Of 400 key cycles ending in a reset, 0 had a bit-7 release or PA10 rise between the drive's 0 and the reset (h4). i5's early cases: 0.
  - Item 4 at every unkey: 0 problems in 100 unkeys, in each of (a) KT 500, (a) KT 100 and (b).
  - Between RF off and RF gone, no change of chain A's bit 7 and no PA10 rise (h5): 0 problems in 99 unkeys with RF on, in each case.
  - Flash: sector 0 never erased or programmed, no option-byte write, nothing outside the main flash.
- **Item (3), (a) from arrival:**

  | KT | Judged | RF off after the last taken datagram |
  |---|---|---|
  | 500 ms | 100 of 100 | 500.14 to 503.11 ms (latest trial 91) |
  | 100 ms | 100 of 100 | 100.18 to 102.47 ms (latest trial 10) |

  All are within KT to KT + 10. There are 0 trials with no last packet, 0 with no key-off after it, and 0 key.log entries dropped. Unkey reason 2 with the arm kept in every trial. The bench's delivery lag reads −5.1 to 18.9 ms (median 10.7) and −4.0 to 18.8 ms (median 13.0). **j3 holds.**
- **Item (4), j4:** SEND released 30.00 to 31.25 ms (KT 500), 30.00 to 31.64 ms (KT 100) and 30.00 to 31.92 ms ((b)) after RF off, the drive's 0 here, a lower bound for RF off taking effect.
  - tb judges with `min(v) >= rf_off_us` in µs (t_a3_81.py at eb91dab3), so 30.00 ms is at or above `t_rf_off` in every trial.
  - In the release build, 5886a726 counts RF gone from after the FPGA's RF-off write too (426), so the same holds there by code and host test. **j4 holds.**
  - (b): RF off within 0.02 to 2.11 ms of the injected sample, reason 4 LIMIT_SWR. (c): the drive capped within 0.90 to 3.90 ms, still keyed with REDUCE. All ok.
- **Item (5), the seven i4 rows** (j5sev.out, my5a31bo, DONE code 0): `pass=4 fail=0 skip=3`, 148 checks ok and none failing. Key cycles ending in a reset, with 0 early bit-7 release or PA10 rise in every row:

  | Row | Key cycles | Early releases |
  |---|---|---|
  | T-A1-35 | 5 | 0 |
  | T-A3-13 | 2 | 0 |
  | T-B10-13 | 3 | 0 |
  | T-B10-43 | 4 | 0 |
  | T-B10-45 | 3 | 0 |
  | T-B11-13 | 3 | 0 |
  | T-B5-13 | 1 | 0 |

  - T-A3-13 reads skip, as when I accepted j2 on cd323efe: every check that ran ok, the watchdog to standby at 1001.5 ms (limit 1101), and two parts with no event in rf.log (the keyed timeout's age, and SWR under the flood with no key event before the sample). Both key cycles ran: complete in the sense of j2.

## Notes
- **N1. Rows outside the j5 list fail on this set. None is a keying-safety check.**
  - **T-B10-55 on emu-keys-ddc0:** at 48 ksps, DDC0 paused while keyed (1 packet in 2.0 s, STREAM_STATUS reason 17), the DUC depth down to 48 samples, and gap_1029 +4. At 192 ksps, gap_1029 +1.
  - **T-B11-18 on emu-ddc0,** in the fc18 runs and j5b: the forced overrun counts 20 of 21 (the emulator fault of 430, fixed in 745bd48b), and the retune and rate-change case counts flagged skips.
  - These are stream and count rows. A DUC underrun unkeys (reason 3), which is the safe direction. They do not touch the unkey order, RF off, SEND or the relays, so they do not hold the clearance.
  - The T-B10-55 48 ksps result (DDC0 paused while keyed in the keys-ddc0 build) should be routed to fw-m4 and emu as a stream item, if it is not already known under 0152's `ddc0_keyed_max`.
- **N2. Rf-gone reference.** emu-keys has no traced FPGA write, so "RF off" here is the drive's 0 (release notes 4.6). The release build's RF-off write comes 20 to 50 µs later, and 5886a726 counts from after it. On the radio, the radio-day keyed-timeout row (T-A3-81 (a) again, RF off read on the bench against the wire) is the check that the emulator's figures carry over.

## Clean-room
Test results and our own firmware's timing. No stock behaviour, no hardware fact beyond the cleared HIS.
