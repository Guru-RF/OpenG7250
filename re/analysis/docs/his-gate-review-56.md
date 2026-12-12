# HIS gate review 56: emu's bench-interface NOTE on the a0558f5b emu-keys trial

- Date: 2026-12-12. Reviewer: openg7250-gate. Asked by openg7250.
- Base: his/next 7ca84726.
- Text under review: `.work/fw-a0558f5-ek-NOTE-trial.txt` (sha256 prefix
  82ff8ca032767714, 15 lines), written by openg7250-emu and meant for fw-m3 and tb. A
  copy is in `.work/clean-room/r56/`.
- Question: may it go to the product side (fw-m3 and tb) as it stands?

## Check, line by line

| Lines | Content | Basis | Ruling |
|---|---|---|---|
| 1–4 | Image, emulator, bench and job ids. Emulator changes: the RCC kernel clock selection registers are kept, and the software-reset request is in the trace | Product and RE-side tooling ids. The emulator changes describe its own model and state no hardware fact | passes |
| 5–6 | No panic. The image's log lines: calibrated, "identity 0x4737454d present". T-A3-74 passes | The product's own log lines. 0x4737454D is the emulator's identity word, already in fw/v2-m3 (review 55) | passes |
| 7–9 | Keying. PA DAC channels 2, 7 and 8 are written with 1, 2 and 3. The T/R lines go to TX levels (PF4 0, PF6 1, PC7 1, PH11 1). PA10 goes low (chain A output enabled) and PB14 high. The bench sends TX I/Q on port 1029 | All of these are in HIS 85 at 7ca84726: bias channels 2, 7 and 8, RESET PB14 and the SPI2 DAC (VERIFIED); the T/R lines and their TX levels (PROBABLE); PA10 as chain A's active-low OE (HIGH). The NOTE reports what the product's image drove; it does not restate them as hardware facts. The words 1, 2 and 3 are tb's simulated bias codes (`encodings.py` P-PWR-5 at d7792204 = 0,1 0,2 0,3), not unit or factory values. Port 1029 is from the P2 spec | passes (nit N1) |
| 9–14 | Unkey with the bench's rf_off.fail fixture. The image logs FAULT code 19 (class 2), resets the PA DAC (PB14 low, channels 2, 7 and 8 = 0), and sets the T/R lines to RX levels and PA10 high. Then the bench sends management requests (command 0x0030), the session ends on the watchdog, and the row times out | The safe-state order is HIS 85's (PB14 low, then 0 to the bias channels, RX levels, PA10 high). The fault code and log lines are the product's own. 0x0030 is a spec management command | passes |
| 15 | Sector 0 and option bytes untouched; no emulator crash | The safety statement agrees with decisions 0023 and 0025 | passes |

**Pin names on the product side.** The rule is that emu sends the product side only
bench-interface terms, and no pin or register map unless the HIS has cleared it. Every
pin and channel in the NOTE is in cleared HIS 85: PF4, PF6, PC7, PH11, PA10, PB14 and
DAC channels 2, 7 and 8. The product's own `emu_keys::FACTS` already asserts the same
values against HIS 85. So the NOTE may go to tb as well.

**Nothing from stock firmware.** The NOTE gives no key sequence or timing from the factory
image. It does not cover SEND, the transmit-enable bits or the bias settle, so the watch
item on completing the key facts is not touched. It contains no EEPROM data and no bias
value of a real unit.

Nit N1, no change needed: "(1, 2, 3)" in line 7 could say "tb's simulated bias codes",
so that no reader takes them for bias values. HIS 85 says safe transmit bias values are
not part of the spec. The emulator has no PA, so the values carry no hardware meaning.

## Verdict

**PASS.** The NOTE may go to fw-m3 and tb as it is. Nit N1 needs no change.
