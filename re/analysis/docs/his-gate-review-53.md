# HIS gate review 53: emu's bench-interface NOTE on the be54bf20 emu-ddc0 trial

- Date: 2026-12-12. Reviewer: openg7250-gate. Asked by openg7250.
- Base: his/next 7ca84726.
- Text under review: `.work/fw-be54bf2-dd-NOTE-trial.txt` (sha256 prefix
  863887702b3d06de, 32 lines), written by openg7250-emu and meant for fw-m4. A copy is
  in `.work/clean-room/r53/`.
- Question: may it go to fw-m4 (product side) as it stands?

## Check, line by line

| Lines | Content | Basis | Ruling |
|---|---|---|---|
| 1–5 | Image, emulator, bench and job ids; "PCs are addresses in fw-m4's own image"; times are radio (emulated) time | Product and RE-side tooling ids; no stock image named | passes |
| 7–12 | GET_STATS counters (rx_lost, rx_late, drdy_gap_max_us), DDC0 packet counts and sequence numbers seen by the host | The product's own counters and packets | passes |
| 13–19 | The emulator's late-service trace: a 0x04 read more than 31 us after the oldest unserved DRDY edge; one late service at the rate change; PC 0x0806EFD6 | 0x04 RX read and the DRDY edge: HIS 80. The 31 us limit is the trace's own definition, labelled as "the emulator's view". The PC is in fw-m4's image. The conclusion is limited to "as the emulator sees it" | passes |
| 20–23 | T-B11-17 and T-B11-18: late services of 62 to 83 us, one per 0x01 frame the product writes; PCs 0x0806EF9E to 0x0806EFE4 and 0x08054CAE | 0x01 config frame: HIS 80. That the frame write holds off the DRDY service is the product's own code, seen in the emulator. No frame content is given | passes (nit N1) |
| 24–25 | Rate index 1 for 192 kS/s, 3 for 48 kS/s, 2 for 96 kS/s | HIS 80: rate index 0–3 is 384/192/96/48 kS/s | passes |
| 26–29 | Bench rows, the product's status packets (a 24-bit step wrap), sector 0 and option bytes untouched | Product and bench results; safety statement agrees with decisions 0023 and 0025 | passes |
| 30–32 | "Reading (not judged)": where the product decides "late" is for fw-m4 | Points at fw-m4's own code; makes no claim about the real FPGA | passes |

I found no stock-firmware behaviour in the NOTE: no sequences, timings, register
values, orders or defaults from the factory image, and no 0x01 byte values. It does
not repeat review 47's L1 (byte 23's low 2 bits): it gives only the rate index, and
HIS 80 states that mapping.

It does not present emulator behaviour as hardware. The NOTE says nothing about what
a late read returns, which HIS 80 F4-Q6 leaves unknown. Its remarks on lateness are
all tied to the emulator's trace.

Nit N1, no change needed: "up to 83 us (4 edges)" in line 22 and "worst hold-off
about 21 us" in line 18 rest on the emulator's DRDY spacing. HIS 80 gives DRDY as
about 48 kHz (MEDIUM) and leaves the absolute rate unmeasured. Line 5 already says
that all times are emulated, so the edge count is not read as a hardware figure. A
later NOTE could add "at the emulator's DRDY rate".

## Verdict

**PASS.** The NOTE may go to fw-m4 as it is. It carries no hardware fact beyond his/next
7ca84726, and nothing from stock firmware. Nit N1 needs no change.
