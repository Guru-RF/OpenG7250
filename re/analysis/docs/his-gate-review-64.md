# HIS gate review 64: fw-m4's local 06ed3d1b, the DDC0 bring-up checklist (docs only), before push

- Date: 2026-12-12. Reviewer: openg7250-gate. Asked by openg7250.
- Base: his/next 447ddb9e.
- Change: 06ed3d1b, local in g7250-fw-m4. Its parent is 4ad95e47, the head of origin
  fw/v2-m4. It adds one file, `product/firmware/docs/ddc0-bring-up.md` (122 lines).
- Author and committer: ON8ST, 258096273+on8st@users.noreply.github.com.
- A copy of the file and the rework diff are in `.work/clean-room/r64/`.

## The parent 4ad95e47 (the reworked 1f3b4376)

Review 63 cleared the local 1f3b4376. That commit was rewritten before the push as
4ad95e47, on the same parent 42e9c259. `git diff 1f3b4376 4ad95e47` touches only
`fpga_gate.rs`:

- **Review 63's N1 is fixed.** `drdy_first`'s doc and the test model now say that "a masked
  edge is lost" is emu's EXTI model (Renode's STM32H7_EXTI), and that the chip's behaviour
  (RM0468) is not relied on.
- **fw-m2's T1 and N1 are added as doc text and a test case.** The text covers the one mask
  window that remains, bounded by the shortest DRDY period of 18.9 µs (the product's ±10 %
  assumption), and the reader going silent if the permit were absent.

These are product facts and labelled emulator facts. **CLEARED**, so fw/v2-m4's cleared
head is now 4ad95e47.

## The checklist, item by item

| Item | Content | Basis | Ruling |
|---|---|---|---|
| Pins | DRDY PE10, STB PE9, CMD PE8 | The HIS 80 pin table: CMD PE8 (with PE9), STB PE9, DRDY PE10. The file says "Pins are named only as HIS 80 names them" | passes |
| §0 | The bus permit build needs the bus parameters from the radio's measured timing, through the HIS and the gate (HIS 80 F4-Q1). P-RX-2 comes through SET_CALIBRATION (the "P-RX-2 route", spec 0060, T-B6-28) | Points to the process. No value is given. The P-RX-2 route is the cleared spec text; D2 is kept | passes |
| §1 | DRDY period about 20.83 µs (48 kHz), the same at every rate; the firmware assumes ±10 % | HIS 80: DRDY about 48 kHz (MEDIUM, absolute rate unmeasured), samples per DRDY by rate index. Labelled as the firmware's assumption, to be measured | passes |
| §2 | Scope on DRDY, STB and CMD; the CMD strobe of the 0x04 command; the emulator's count of 921 instructions per service; the M7 at 64 MHz | HIS 80 pins and 0x04. The instruction count is labelled as the emulator's. 64 MHz is the product's HSI choice. The budget values are the product's own constants | passes |
| §3 | drdy_gap_max_us; emu's trials gave 25 to 42 µs | Product counters and labelled emulator figures | passes |
| §4 | Stream reads: rx_late, rx_lost, net_send_dropped, sequence numbers, byte 30 bit [0], the console load line | Product and spec terms. "The CH394's previous SEND" is the socket command (HIS 40) | passes |
| §5 | SCK on the CH394's SPI6 with a scope; a build up to HIS 40's board-link bound, about 17 MHz (MEDIUM), never above; HIS 40 gives 62 MHz for the chip | HIS 40's SCK bullet, its own values and tags, as cleared in reviews 58 and 59. 722 µs at 16 MHz is the product's own arithmetic | passes |
| §6 | wfe residual: 0x0804085C in 4ad95e47; emu suspects its own WFE wake; on the radio, look for a DRDY edge without an STB burst; a debug build that captures line 10's pending and mask bits, SEVONPEND | The address is in fw-m4's own image (the executor's wfe), not in a stock image. The emulator suspicion is labelled. EXTI line 10 is HIS 80. SEVONPEND is the public Arm architecture | passes |
| §7 | Table of measured value, constant and guarding test | Product constants. The SPI6 bound is "the HIS's" | passes |

**Safety.** The checklist says "TX stays off throughout. Nothing here keys the radio." Every
measurement is a receive-stream or digital-link check. The stream needs the bus permit
build, which itself waits for the measured bus timing to clear the gate. This agrees with
decisions 0023 and 0025.

Nothing in the file goes beyond HIS 80 and HIS 40 at 447ddb9e. It carries no stock-firmware
value, sequence or timing, and no EEPROM data.

## Verdict

**CLEARED.** 06ed3d1b may be pushed, and there are no findings. The parent 4ad95e47,
already on origin, is also cleared, with review 63's N1 fixed.
