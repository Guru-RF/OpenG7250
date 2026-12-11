# HIS gate review 52: clean-room check (fw/v2-m1, fw/v2-m3, fw/v2-m4, tb/v1.1, spec/draft)

- Date: 2026-12-11. Reviewer: openg7250-gate. Asked by openg7250.
- Base: his/next 7ca84726.
- Ranges asked: fw/v2-m1 72013149..029007a2, fw/v2-m3 54f7be07..965c1b52, fw/v2-m4
  af7aea35..33470956 (with 741ab4f6 and be54bf20), tb/v1.1 28be53e9..7d8d38cc and
  spec/draft ab602bcc..976e69e1.
- Diffs and the added-line extracts are in `.work/clean-room/r52/`; gaps.py lists the
  gaps.

## Scope and gaps

Every range was reviewed from its last cleared head. Each such head is an ancestor of
the range's end.

- **fw/v2-m1, from 443dcf0c (review 47).** The gap holds 8 commits: 250db1e3,
  4278d7c0, 5417d70b, c3e1bd0c, c6f5872e, d55d7996, ed8323f9 and 72013149. Diff
  443dcf0c..029007a2.
- **fw/v2-m3, from 3d730c04 (review 44).** Commits not already in fw/v2-m1 029007a2:
  54f7be07 (gap), 05dc5121, 67574b97, 18f98451, 323443b6, 33808295, 411fd161,
  4b8775d5, 4a419808 and 965c1b52. Its three merges of fw/v2-m1 (407fd384, be328572,
  e48fa6fb) were checked with `git show --cc`.
- **fw/v2-m4, from 07c0d40d (review 45).** af7aea35 is older than 07c0d40d, so there
  is no gap. Commits not in fw/v2-m1 or fw/v2-m3: 741ab4f6 and be54bf20. Its merges
  (8997d936, d578b6b9, 33470956) were checked with `--cc`.
- **tb/v1.1, from 591c083f (review 47).** The gap holds cce7eb24, f9cfd06f,
  d30053b5, 0cb2ac95 and 28be53e9. Diff 591c083f..7d8d38cc.
- **spec/draft, from 2faf8fb8 (review 47).** The gap holds 24e52062, 841a3f4d and
  ab602bcc. Diff 2faf8fb8..976e69e1.

## Findings

### fw/v2-m4 741ab4f6 (MODER and the waits)

- **The waits.** They are now core-cycle counts computed at compile time from the
  permit's parameters (`BusWaits::of`, the same rounding as before). The core clock is
  the product's own: SYSCLK = HSI, 64 MHz, no PLL. That is RM0468's HSI, not a crystal,
  so D1 does not apply. No bus timing value is new: the radio's permit (`CLEARED`) is
  still None. The emulator permit's zeros are the 0134 H1 values (review 36).
- **D0–D7 switched with one MODER read-modify-write each way.** The masks touch only
  bits 0–15 (PE0–PE7) and are host-tested on all 32 bits. This is a product design
  choice, and a sound one.
- **N1 (nit, no rerun needed).** The comments in fpga.rs and fpga_gate.rs say HIS 80
  "has the MCU switch D0-D7 as one direction change" / "describes the MCU switching
  'D0-D7 to inputs' and back as one direction change". HIS 80 ("Who drives D0–D7",
  F4-Q1) says only that the MCU first switches D0–D7 to inputs before the FPGA drives
  them, and back to outputs only after STB is low. It says nothing about the eight
  pins changing together. The citation credits HIS 80 with a property it does not
  state. If the property were read from the factory image, it would be stock
  behaviour. At the next touch, reword it as: "one write for the eight pins (the
  product's choice); [HIS] HIS 80: D0–D7 to inputs before the FPGA drives them, back to
  outputs only after STB is low".

### fw/v2-m4 be54bf20 (drdy_gap_max_us)

A firmware-own `GET_STATS` entry: the longest time between two DRDY services of one
run. The only hardware reference is HIS 80's about 48 kHz DRDY, already cleared. The
emulator's fixed period is named as the emulator's. Passes.

### fw/v2-m1

- 72013149: FPGA command 0x0B is in `FORBIDDEN_COMMANDS`. The scans pin PC2, PA8, PC8
  and PH13 as never named, and the safe-state table may list them only as
  `LeaveUntouched`. This is HIS 7ca84726, cited by commit.
- The CTRL link's USART2, PD5 and PD6 are never named in code (HIS 70).
- The rest is product only:
  - T-A1-30's limits before the reply;
  - 0135's fresh entry (5417d70b);
  - the A1 re-audit test rows;
  - the configure-site scan.

### fw/v2-m3

The A1.9 commanded-reset wait (hold the reply, 59 at t_reset_wait, judge again before
the reset), arms getting MAINTENANCE while a reset is under way, a key under way given
up by a retune, an abort or an RF-path change (F2, K1), token tests, and the emu-keys
log lines. All of it is protocol and product logic. The one constant, T_RESET_WAIT_MS
2 s, is the spec's. The test's 122.88 MHz is P2's phase-word base. HIS-13 is cited, not
extended. No new pin or level.

### Merges

The `--cc` resolutions combine fw/v2-m1's clippy let-chains and the ddc0_path doc with
the fw/v2-m3 and fw/v2-m4 sides as cleared before (the key steps' HIS 85 citations,
build.sh's release list, the `on_emulator` field). There is no content of their own.

### tb/v1.1 and spec/draft

- The model fixture `token.set`, with T-B8-17, T-A1-35 (DHCP on the emulator's
  server), T-A1-32, T-A1-52 and the retransmissions.
- product/spec is synced from spec/draft ab602bcc.
- A1.9, B10.2 item 3 and C5.5.6 item 5: MAINTENANCE while a reset is under way.
- The T-A1-49, -52 and -80 rows.
- The emu-ddc0 trial-1 row. It cites 0134 H1 to H6 and "byte 23 per H3", the cleared
  model answers, and "48 kHz DRDY load" (HIS 80).

None of it is a hardware statement.

## Verdict

**CLEARED, with nit N1.** N1 is a citation that overstates HIS 80 in two comments of
741ab4f6: reword at the next touch, no re-review needed.
