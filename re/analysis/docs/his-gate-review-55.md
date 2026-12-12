# HIS gate review 55: emu's bench-interface NOTE on the 23df38ce emu-keys trial

- Date: 2026-12-12. Reviewer: openg7250-gate. Asked by openg7250.
- Base: his/next 7ca84726.
- Text under review: `.work/fw-23df38c-ek-NOTE-trial.txt` (sha256 prefix
  65a2997710bd82ef, 24 lines), written by openg7250-emu and meant for fw-m3. A copy is
  in `.work/clean-room/r55/`.
- Question: may it go to fw-m3 (product side) as it stands?

## Check, line by line

| Lines | Content | Basis | Ruling |
|---|---|---|---|
| 1–4 | Image, emulator, bench and job ids. The bench writes its simulated calibration set with SET_CALIBRATION | Product and RE-side tooling ids. The calibration set is tb's simulated one, not EEPROM data (D2) | passes |
| 6–8 | The image's own log lines: NOT_CALIBRATED, then "identity 0x4737454d present", then calibrated after SET_CALIBRATION | 0x4737454D ("G7EM") is the emulator's own identity word. It is already in fw/v2-m3 (`emu_keys::IDENTITY`, CHANGELOG, forbidden.rs). It is not a hardware value: the Main reads 0 there (HIS 10) | passes |
| 9–15 | T-A3-80: P2 High Priority byte 4 goes from 0x01 to 0x03 (PTT). The image drives the CH394 reset line low and a software reset follows. The image's log: "restart: stop panic", FAULT code 17 (class 1). No T/R line, chain or PA DAC change before the reset | Byte 4 is a P2 spec byte. The CH394 reset line is RST# in HIS 40 (VERIFIED); the NOTE names no pin. That the line goes low on the panic path is the product's own code. The log lines, the fault code and the app clock are the product's own. T/R lines, chains and the PA DAC are HIS 85 terms, stated here only as "no change" | passes |
| 16–19 | T-A3-74 shows the same panic. Later the image calibrates again, and the bench clears the set (store compaction) | The product's own log lines and bench actions | passes |
| 20–21 | Row results. Sector 0 and option bytes are untouched | Bench results. The safety statement agrees with decisions 0023 and 0025 | passes |
| 22–24 | For fw-m3: what in the key path panics. On request, emu can add the core's PC and fault registers at the panic | Points at the product's own code. The offer describes the emulator's tooling, not hardware | passes |

I found no stock-firmware behaviour in the NOTE. It contains:
- no factory sequence, timing, register value or order;
- no EEPROM content;
- no hardware fact beyond his/next 7ca84726.

The key facts in `emu_keys::FACTS`, such as SEND on the FPGA and bias settle, are not
repeated in the NOTE. The watch item on completing the key facts is not touched.

## Verdict

**PASS.** The NOTE may go to fw-m3 as it is. There are no findings.
