# 0127 — The ATU latches and the SEND contact in the unkeyed RF-path test

- Status: accepted (ON8ST, 2026-12-06, "0127 (a)" for both questions, relayed by the openg7250 session); proposed 2026-12-06. Drafted at ON8ST's request (2026-12-06, relayed by
  the openg7250 session), from points 1 and 2 of `analysis/radio-day-checklist.md` section 4.3.
- Date: 2026-12-06
- Builds on: 0122 (P-ATU-1 a board value, confirmed by "unkeyed relay clicks per bit, then a tune
  cycle under the measurement build"), 0125 (`RF_PATH_TEST`), 0123, 0105, 0032 (the ATU until
  P-ATU-1), 0035 (freeze rule); A3.9b, Annex P "Measurement build", Table A1-2, A1.7, Table P-1
  P-ATU-1 and P-ANT-1; [HIS] HIS 85 "SPI1" (the ATU latches PD13, PG2, PG5; strobes inactive
  high, MEDIUM), "Antennas" (antenna selection most likely PD13 bits 4–5, MEDIUM), "Open" (no safe
  latch value; which T/R line is SEND); [HIS] HIS 90 (F1-Q5).
- Questions for ON8ST:
  1. Does `RF_PATH_TEST` in a measurement build gain a longer form that also writes the three ATU
     latches unkeyed, so that the bit meanings of P-ATU-1 and P-ANT-1 can be confirmed by relay
     clicks (yes = (a))?
  2. During a 0.7 test state, may a passive high-impedance probe sit on the rear SEND contact
     (yes = (a))?

Applied (2026-12-06, at acceptance): Table A1-2 and Annex M (the 5-byte form), A1.7 (the latch
values in the log entry), A3.6 and A3.9b (the exception), Annex P "Measurement build" (the latches,
the arm refusal until the next start, the power-off rule, the SEND probe), T-A1-111 new;
`analysis/measurement-protocols.md` 0.7 steps 5 (latches, data-file check "0.7-4") and 6 (SEND,
"0.7-5"). ON8ST confirmed with it (2026-12-06) that the HackRF's 60 dB attenuator is 50 Ω and rated
as the dummy load for the cap in force (protocols 0.2, 0.3).

Apply notes:
- fw (measurement build only):
  - `RF_PATH_TEST` 0x0071 accepts 2 or 5 bytes; any other length gets 17. In the 5-byte form a
    T/R state other than 0 gets 48, before any write.
  - Write chain A first, then PD13, PG2 and PG5, one strobe pulse each. Keep PB14 low for the
    whole test state.
  - At the end, do not touch the latches. Set a RAM flag "latches written": while it is set,
    every arm gets `NOT_CALIBRATED` and `ATU_STATE` reads 5. Any start clears it.
  - The A1.7 entry carries the three values. A release build still answers 16.
- ctl:
  - `measure rfpath --step atu`: protocol 0.7 step 5, one 5-byte command per latch bit (frame 0,
    T/R 0).
  - `--step send` or within `settle`: step 6, the probe readings typed in.
  - Data-file rows "0.7-4" and "0.7-5", hardware facts only, judged by no check.
  - preflight: a keyed step waits while the log shows a 5-byte test state since the last
    power-on start (start entry: power-on).
- tb: T-A1-111 (reference model, measurement build; `hw.observe` for the strobes). T-A1-109
  stands for the 2-byte form.

## Context

0122 makes P-ATU-1 a board value, to be fixed once HIS-08's latch meanings are confirmed on the
radio: "unkeyed relay clicks per bit, then a tune cycle under the measurement build". P-ANT-1 is
in the same PD13 latch (HIS 85, MEDIUM). Both are in the freeze rule.

No build can write those latches today:
- A3.9b and Annex P keep them unwritten, with their strobes held inactive and never pulsed,
  until P-ATU-1 is set;
- `RF_PATH_TEST` (0125) writes chain A and the T/R lines only.

So the relay clicks of 0122 cannot be made. P-ATU-1 and P-ANT-1 cannot be set, `tx` bit 4 can
never be 1, and M4 cannot close on the radio.

The SEND contact: 0125 and protocol 0.7 have nothing connected to the rear SEND, TUNER and ALC
contacts. Which T/R line is SEND is a pin fact that fw's key sequence waits for (E-PINS). Step 1a
of the protocols (ON8ST's go, 2026-12-06) records it while the factory firmware keys. A 0.7 test
state with T/R state 1 would show it on this firmware without RF, but only if something may
watch the contact.

## Decision (proposed default, (a))

**The latches (question 1)**
1. `RF_PATH_TEST` (0x0071, measurement builds only) takes a second form of 5 bytes:
   - the chain A frame (u8);
   - the T/R state (u8), which MUST be 0 in this form, else 48;
   - one value (u8) each for the latches PD13, PG2 and PG5, in that order.

   Each 5-byte command writes the three latches, one strobe pulse each, after chain A. The 2-byte
   form is unchanged and writes no latch. Any other length gets 17.
2. The refusals of 0125 apply unchanged: 57 in a session, 50 while armed or keyed, 58 during an
   update, 48 under the flag. PB14 stays held low for the whole test state.
3. **No safe value is known, so none is restored.** When the test state ends, chain A, the T/R
   lines and PB14 return as 0125 says, and the latches keep the last value written. From then
   until the next start, the measurement build refuses every arm with `NOT_CALIBRATED`, and
   `ATU_STATE` reads 5. The strobes are again held inactive and never pulsed.
4. The latches are external and keep their content over a reset without power loss. So the bench
   rule is: after a 5-byte command, the radio is powered off (DC removed) before any keyed step.
   ctl's preflight checks the log for a latch write since the last power-on start (A1.7).
5. A1.7 logs each 5-byte test state with its frame and the three latch values, as for 0125.
6. Protocol 0.7 gains check 4, the ATU and antenna latches. For each latch and each bit, with all
   other bits as in the frame before, record the relay that clicks and, for PD13 bits 4–5, the
   antenna port that connects (an ohmmeter or a low-level generator through the receive path, as
   check 1). The results go into the 0.7 data file as hardware facts. The RE side puts them into
   the HIS through the gate, and the product side fixes P-ATU-1 and P-ANT-1 from the cleared HIS
   by a spec change (0122 point 1).
7. The tune cycle 0122 names comes after the latch meanings are in the HIS. It is not part of
   this decision.

**The SEND contact (question 2)**
8. During a 0.7 test state, a passive high-impedance probe may sit on the rear SEND contact,
   against the chassis: a voltmeter or a scope probe of at least 1 MΩ, with nothing else
   connected. It reads the contact's level with T/R state 0 and with T/R state 1 to tell which
   T/R line is SEND. The TUNER and ALC contacts stay free.
9. If the passive reading shows no change, so the output may be open-collector and float
   unloaded, a pull-up of at least 10 kΩ to at most 5 V from a bench supply may be added for that
   check only. The line then sinks at most 0.5 mA.

## Safety reasoning

**The latches**
- Nothing is keyed. PB14 holds drive and bias at VrefL (HIS 85, VERIFIED) and no DUC I&Q is
  accepted (the flag is cleared). Dummy loads are on both ports (0.2). A relay that switches
  with no RF on it does not hot-switch.
- An unknown latch value is no worse than today's power-up state, which is unwritten and just as
  unknown (HIS 85 "Open"; F1-Q5). The arm refusal until the next start (point 3) and the power
  cycle before any keyed step (point 4) return the radio to that state before RF.
- Writing the antenna bits (PD13 bits 4–5, MEDIUM) may change which port is connected. With dummy
  loads on both ports and nothing keyed, that is harmless.

**The SEND contact**
- The rule "nothing on SEND" in 0125 exists so that no external amplifier or sequencer keys
  while T/R state 1 is set. A probe of 1 MΩ or more draws at most 15 µA at 15 V and keys nothing.
- The optional pull-up of point 9 loads the line no more than an amplifier's keying input
  connected to it would. It is a bench supply limited to 5 V, not an amplifier.
- This is reasoning, not a HIS fact: the HIS does not give the SEND circuit (HIS 85 "Open"). If
  the HIS later gives one that a pull-up could harm, point 9 falls away.

## Alternatives considered

- (b) A separate command for the latches (0x0072), with its own 2 s end and log entry. The same
  exposure, one more command for fw, ctl and tb. The longer form keeps one test state and one
  end rule.
- (c) The latch meanings only from step 1a: the factory firmware's latch frames captured during
  its own ATU and antenna changes, given to the RE side for the HIS. This needs no firmware
  change. But it shows only the values the factory firmware chooses, not each bit's effect. It
  can be done anyway, besides (a).
- For question 2: (b) SEND only from step 1a, while the factory firmware keys; 0.7 unchanged.
  This works if 1a runs, but leaves no unkeyed cross-check on this firmware.

## Cost

- Spec text:
  - Table A1-2 and Annex M: the 5-byte form;
  - Annex P "Measurement build": the latches, the arm refusal until the next start, and the
    power-off bench rule; the SEND probe;
  - A3.9b: a sentence naming the exception;
  - A1.7: the log entry;
  - T-A1-109 extended, or a new T-A1 test;
  - `analysis/measurement-protocols.md` 0.7 check 4 and the data file.
- Firmware (fw): the 5-byte form; the latch strobes driven only in it; the arm refusal flag.
- ctl: `measure rfpath --step atu`; the preflight log check.
- tb: the test.

## Consequences

- Spec Table A1-2, Annex M, Annex P "Measurement build", A3.9b, A1.7, Annex X3;
  `analysis/measurement-protocols.md` 0.7; `analysis/radio-day-checklist.md` section 3.

## Sources

- Spec A3.9b, A1.7, Table A1-2, Annex P "Measurement build", Table P-1 (P-ATU-1, P-ANT-1); [HIS]
  HIS 85, HIS 90; decisions 0032, 0035, 0105, 0122, 0123, 0125; ON8ST's answers of 2026-12-06,
  as relayed.
