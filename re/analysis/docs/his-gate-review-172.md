# HIS gate review 172: design review, fw-m4's item 3 (the overlapped 1029 read), design A

- Subject: fw-m4's design note item3-overlap-design.md and its timing model item3_overlap.py, both in fw-m4's .work (20 Dec). There is no code yet.
- Cleared HIS base: his/next 40d38eb1.
- Verdict: **CLEARED as a design.** Design A rests on cleared HIS 40 facts, on CH394 register procedures already cleared in the driver, and on public RM0468 facts.
- One point is not a HIS fact: that a longer gap between the payload read and RX_RD and RECV is allowed. It is MEDIUM (C1 below).
- The code review should check two conditions, C1 and C2, and one observation, O1.
- Rejecting design B is right. It would need BDMA_CNDTR's count and the order of the DMA's writes against its decrement, and the HIS does not give either.

## What design A uses, and the basis of each

| Claim of the design | Basis | Tag |
|---|---|---|
| The CH394 is the only device on SPI6 | HIS 40 | HIGH |
| SPI mode 0, 8-bit, MSB first; CS# PG15 a GPIO, active low | HIS 40 | VERIFIED |
| SCK at most about 17 MHz on the board link | HIS 40 | MEDIUM (the design keeps 16 MHz) |
| The 8-byte receive header (source IP, port, length) before each datagram | HIS 40, CH394DS1 §12.2.4 | VERIFIED |
| Sn_RX_RSR, Sn_RX_RD, Sn_IR, Sn_CR RECV, Sn_RXBUF_SIZE: the CH394 register map | CH394DS1, HIS 40; in fw and cleared since reviews 72 and 136; buffer sizes in review 11 | VERIFIED (datasheet) |
| BDMA reaches only SRAM4, and SPI6 is served by BDMA | RM0468, a public MCU fact (D3 domain) | public |
| The Backup SRAM is never used as a buffer | HIS 15 rule 4; stock-firmware-reinstallable rule | rule |
| The data cache is off (only the I-cache is on) | fw's own main.rs | product fact |

The SPI6 transcript of each datagram stays byte for byte that of `udp_recv_tail`, in the same order. No new register, no new command and no new bus format is used.

## The question: is a longer gap before RX_RD and RECV allowed?

### What design A changes in time

- Today: RX_RSR, IR clear, header, then payload, a copy, RX_RD write and RECV, and then the handling.
- Design A: the handling of datagram k runs while datagram k+1's payload is on the bus. The RX_RD write and RECV of k+1 come at the later of (the end of the transfer) and (the end of k's CPU handling).
- With the design's numbers (handling about 264 µs, transfer 727.5 µs) the transfer nearly always ends last. So in most packets RX_RD and RECV come about when they do today. The gap grows only when the CPU work, stretched by the DRDY service, runs past the transfer.

### What the cleared facts say

- HIS 40 and CH394DS1, as HIS 40 quotes it, give **no time bound** between reading a socket's receive data and writing Sn_RX_RD and issuing RECV.
- The receive flow is host-paced. The chip frees receive buffer space when the host issues RECV, and the receive pointer is the host's to move.
- HIS 40 gives no receive timeout. Sn_RX_RD, Sn_RX_RSR and RECV have a register-model meaning, and none of them describes a timeout.
- **"No bound" is the absence of a documented bound, not a stated fact.** So "a longer gap is allowed" is **MEDIUM**: it holds for the datasheet's register model, but no datasheet text or radio evidence shows it.
- The same kind of gap already occurs in every image so far. The DRDY interrupt takes about 67 % of the CPU at 192 kS/s and preempts the net task between any two steps of `udp_recv_tail`. So gaps of hundreds of µs between RX_RSR, the header, the payload, RX_RD and RECV are already normal. Design A adds no new kind of gap, only a longer one.
- This evidence is from the emulator only. The emulator's CH394 model is not hardware evidence (HIS 40 says so).

### Chip select held low with SCK idle

- When the transfer ends before the CPU work, CS# stays low with SCK idle until `udp_recv_finish` polls the transfer and raises it.
- The kept write (DeferredWrite) already does the same, and review 61 cleared it.
- In SPI mode 0 the CH394 acts only on clock edges inside a CS#-low frame. No maximum CS#-low time is documented.
- Design A therefore adds no new hardware assumption here, as long as the read is kept exactly like the write: the same CsDevice path, and Drop finishes it (fw-m2's I1).

## Conditions for the code review

- **C1. The wording and a radio check.**
  - The code and its comments must not cite HIS 40 or the datasheet for "a longer gap is allowed". Cite it as MEDIUM, from the host-paced register model, with no documented bound.
  - Before the radio day, add a check to the radio checklist: on the radio, keyed beside a DUC stream at 192 kS/s with the overlap on, the 1029 data is intact (no lost or torn datagram counted by the bench, and no unexpected Sn_IR or RX_RSR state).
  - A build or runtime switch back to the blocking path would make that check a comparison. This is a suggestion, not a requirement.
- **C2. Nothing else touches SPI6 or the BDMA channel in the window.**
  - The design shows this for the net task: `duc_iq_cpu` takes no `Chip`, and every access finishes the kept read first.
  - The code review must also show it for interrupts and any higher-priority executor. The DRDY interrupt and any other ISR must not touch SPI6, its BDMA channel or PG15.
  - It must show that a datagram's buffer is never handed to the BDMA while it is still being read. The swap guard covers this.

## Observation O1 (performance, not a HIS matter)

- Socket 1029 has 4 KiB of receive buffer (proto sockets.rs). That holds two whole datagrams of 1455 + 8 bytes, not three.
- Under design A, the space of datagram k+1 is freed no earlier than today, and later only when the CPU work runs past the transfer.
- If the chip's buffer is already holding two datagrams, a later RECV can cost a datagram at the chip. That risk exists today too.
- The read_bounds model should count chip-side drops at 4 KiB. That sizing is the product's choice, not a HIS fact.

## Other points

- The order of chip actions moves slightly. A foreign source's `old_owner_packet` for datagram k now comes after datagram k+1's read. That is a spec and timing matter for the product side, not a HIS one.
- The 1027 check after each read, the status packet before each read, and the 0145 keyed slot stay as cleared.
- The keyed slot's 5 ms rule now reads a FIFO level up to one packet lower. That is the safe side, as the design says.
- The model's figures (emu's long-pass line on 2a89969e, 727.5 µs for 1455 bytes at 16 MHz) come from our own fw on the emulator, not from stock firmware.
- The design note names no stock-firmware sequence, timing or value.

## Safety (0023, 0025)

- The design changes no safety path. The safety tick's place and end_if_link_down are unchanged.
- A failed transfer drops only that datagram, as today, and a held datagram is still handled.
