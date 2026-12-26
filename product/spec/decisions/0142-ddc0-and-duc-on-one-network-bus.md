# 0142 — DDC0 and DUC I&Q on one network bus

- Status: accepted (ON8ST, 2026-12-15, (a), relayed by the openg7250 session); drafted
  2026-12-15. From fw-m4's keyed bus budget (the 0141
  side note) and fw-m4's joint-rate limit, relayed by the openg7250 session; measured by emu
  (ek45); draft by this session the same day.
- Date: 2026-12-15
- Builds on: Table B2-2 and "High Priority bursts" (0053, 0054), B10.7 "DUC I&Q bursts" (0141) and
  "DUC FIFO while unkeyed" (0022 §63), B6.5 and B11.7 (planned pauses: skipped numbers without
  byte 30 bit [0]), Table M-6 (`rx_lost`, `rx_late`, `gap_1029`, `duc_not_tx`), `STREAM_STATUS`
  (B5.8), record B4.8, D7 (keyed: a High Priority packet at least every 100 ms), P-NET-1 (bus clock
  about 17 MHz seen in use).
- Question for ON8ST: may DDC0 pause while keyed where the bus cannot carry it beside the DUC
  stream, and DDC0 have the bus first while unkeyed, with the record stating the DDC0 rate that
  runs keyed (yes = (a))?

Applied (2026-12-15, at acceptance): B10.7 "DDC0 beside a DUC stream" (items 1 to 3) and the
scope of "DUC I&Q bursts"; B2.3 "High Priority bursts", "Beside a DUC stream" (item 4); B4.8
Table B4-1 `ddc0_keyed_max` at 0xCF, so the record becomes version 1.2, `cap_length` 208, range
0x0000–0x00CF (B4.2, B4.9, the register map; B4.10 rule 1); Table B8-3 stream reason 15 and its
place in the order; B11.7 and Table M-6 (`rx_lost`, `rx_late`): the keyed pause is a planned
pause; Annex X1 D35; T-B5-20 (without a DUC stream), T-B4-12 (version 1.2), new T-B5-25,
T-B10-55, T-B10-56, T-B10-57; annex-aethersdr (208 registers). Folded in at acceptance on fw-m4's
question: while TX is not armed, item 3 lets the firmware read each 1029 packet only as far as
the chip's header and the sequence number, since no key comes before an arm (B10.2) and from the
arm on it reads in full.

Addendum (2026-12-15, editorial, ON8ST's choice relayed by the openg7250 session): no emulator
build both keyed and ran DDC0 (Annex P kept `emu-keys` and `emu-ddc0` apart). ON8ST allows one
combined emulator-only image, built by fw-m4, never for a radio, gate-reviewed: the "emulator
keying and DDC0 build" of Annex P. The run that sets `ddc0_keyed_max` to 48 (item 1) and the
keyed DDC0 parts of T-B10-55 and T-B10-56 run on it.

## Context

The CH394 is reached over one SPI bus. P2 runs DDC0 and DUC0 at once (full duplex), and a host
may stream DUC I&Q unkeyed too (B10.7). Measured on the emulator at the image's bus clock (emu
ek45: image 8f62d9e2 `emu-ddc0`, tb a2b2763e, emulator cefa4971; bus timing on, uncounted):

| Load | Bus busy share | DDC0 |
|---|---|---|
| DUC feed alone at 192 ksps | 0.652 (about 815 µs per 1250 µs packet) | — |
| DUC 192 + DDC0 192, unkeyed | 0.606 | 7 packets in the run: nearly silent |
| DUC 192 + DDC0 96, unkeyed | 0.618 | 76 packets, 8223 numbers missing (`rx_lost` +8329); host load spoiled the run (indication) |
| DUC 192 + DDC0 48, unkeyed | 0.643 | 895 packets, 4905 numbers missing (`rx_lost` +4913) |

The longest net pass was 15 ms to 29 ms (`busy_pass_max_us`), and `gap_1029` rose by 6 to 25.
The bus share stays below 1 while DDC0 loses most of its packets, and a PC sampler puts the time
in the image's receive service and run loop, not in the network chip's code. So two limits act:

- **The bus.** At about 815 µs per 1444-byte packet, DUC at 192 ksps takes about 65 %. DDC0 at
  the same cost per packet adds about 17 % at 48 ksps, 33 % at 96 and 65 % at 192. So DDC0 at 96
  or 192 cannot run beside a DUC stream at this clock. At 48 the total is about 82 %, which fits
  only if the image's own passes are fixed.
- **The image.** At 48 ksps the bus has room, yet DDC0 loses most of its numbers and passes of
  15 ms or more break the 2 ms bounds of 0054 and 0141. That is the firmware's to fix (fw-m4), not
  the spec's.

The joint case also needs a rule: 0054 item 2 (port 1027) and 0141 item 2 (port 1029) each allow
packets 1 ms apart without end, and both together need more than the whole bus for the reads
alone (fw-m4: about 1027 µs per ms).

In this version every radio has `tx` bit 4 = 0 until it is calibrated, and its DUC I&Q is then
discarded whole (B10.7, `duc_not_tx`); reading it still costs about 65 % of the bus.

## Decision ((a), accepted)

1. **Keyed.** A new record field, `ddc0_keyed_max` (B4.8), states the highest DDC0 rate that runs
   while keyed with a DUC stream, at the bus clock of the build. If the host's DDC0 rate is above
   it, DDC0 pauses for the keyed interval as a planned pause of the key sequence (B11.7): its
   sequence numbers skip by the packets not sent, without byte 30 bit [0], and count in neither
   `rx_lost` nor `rx_late` (Table M-6). `STREAM_STATUS` shows DDC0 reason "paused while keyed"
   (a new code, Table B8-3) for the time. At the clock that works the field is 48 ksps once an
   emulator run shows DDC0 at 48 beside a keyed DUC stream without loss and within the 2 ms
   bounds; until then it is 0, and DDC0 pauses at every rate while keyed. A faster clock
   (P-NET-1) raises it.
2. **Unkeyed.** DDC0 has the bus first. Port 1029 is read as the budget allows: a DUC packet the
   chip drops unkeyed is not a fault and shows only in `gap_1029`. 0141 items 1 and 2 hold while
   keyed, and unkeyed only while DDC0 does not run. The FIFO of B10.7 keeps the newest samples it
   has read, at most 25 ms; at the key the reads of 1029 come first from the first step of the key
   sequence on. A host that sends its I&Q with or shortly before its PTT edge may therefore lose
   its first samples before the key while DDC0 runs.
3. **DUC discarded anyway.** While the owner's DUC I&Q is discarded whole in any case (`tx` bit 4
   = 0, or no session; B10.7), the firmware MAY leave port 1029 unread and let the chip drop it;
   `duc_not_tx` then counts only the packets read, and `gap_1029` shows nothing for packets never
   read.
4. **High Priority beside a DUC stream.** While DUC I&Q streams, 0054 item 1 (two High Priority
   packets back to back, no third within 2 ms) holds as it is, and 0054 item 2 holds for packets at
   least 10 ms apart, not 1 ms. Without a DUC stream 0054 holds unchanged. A host SHOULD, while it
   streams DUC I&Q, send High Priority packets at least 10 ms apart, merging the changes of 10 ms
   into one packet. (Budget at 10 ms: High Priority about 8 %, DUC about 65 %, status and telemetry
   about 5 %.)
5. **Spec text:** B10.7 (items 2 and 3; the scope of "DUC I&Q bursts"), B2.3 "High Priority
   bursts" (item 4), B11.7 and Table M-6 (the keyed pause as a planned pause), B4.8 (the field),
   Table B8-3 (the reason), Annex X1 (a D-row: DDC0 pauses while keyed where the bus cannot carry
   both), T-rows: T-B5-20 without a DUC stream; new cases for the keyed pause, for unkeyed DDC0
   beside a DUC stream, and for High Priority at 10 ms beside a DUC stream.

## Alternatives considered

- (b) **Cap DDC0 per pass, losses counted as unintended** (`rx_lost`, byte 30 bit [0]): DDC0
  runs keyed at every rate but loses most of its packets at 96 and 192 by design; a host sees a
  steady stream of "unintended" losses that are in fact planned, and the counters lose their
  meaning (Table M-6).
- (c) **Wait for a faster clock** (P-NET-1, up to 62 MHz in [CH394]): at about 50 MHz the shares
  fall to about a third and 192 + 192 fits (about 45 %). It depends on the HIS; until then the
  spec still needs (a) or (b). The field of item 1 lets (c) follow without a new decision.
- (d) **Pause DDC0 whenever a DUC stream runs**, keyed or not: simplest for the bus, but a host
  that streams DUC I&Q unkeyed (B10.7 allows it) would get no reception at all.
- (e) **Lower DDC0's rate while keyed:** changes the host's stream format in the middle of a run;
  rejected.
- (f) **Leave it:** full duplex at 192 does not fit by measurement, and the spec's MUSTs in 0054
  and 0141 cannot both be met.

## Recommendation

(a). It keeps reception whole while unkeyed, which a host needs, and gives up DDC0 only while
keyed, where most hosts mute or ignore reception anyway. The pause uses B11.7's existing planned
pause, so no counter changes meaning. The record field makes the limit visible to a host and lets
a faster clock lift it. Item 3 frees about 65 % of the bus on every radio that is not yet
calibrated, at no cost. Item 4 makes 0054 and 0141 jointly holdable.

## Cost

- Spec text: as item 5.
- Firmware: the keyed pause (a planned pause, as at a retune); the read priority (DDC0 first
  unkeyed, 1029 first keyed); the record field; item 3 optional. Separately, fw-m4 fixes the
  image's passes that lose DDC0 at 48 and exceed 2 ms (not a spec matter).
- tb: the new cases; emu: the 48 ksps keyed run that sets the field. Hosts: the High Priority
  pacing of item 4 while streaming DUC.

## Consequences

- Applied as above. fw: the keyed pause, the read priority, the record field (0 until the 48 ksps
  emulator run), item 3 optional, and the image's own passes (losses at 48, passes over 2 ms);
  tb: the new rows; emu: the 48 ksps keyed run that sets the field.

## Sources

- Spec B2.3, Table B2-2, B4.8, B5.8, B6.5, B10.7, B11.7, Table M-6, Table B8-3, Annex X1 D7;
  decisions 0053, 0054, 0141, 0022 §63; P-NET-1; [CH394]; emu's ek45 figures and fw-m4's estimates,
  relayed by the openg7250 session (2026-12-15).
