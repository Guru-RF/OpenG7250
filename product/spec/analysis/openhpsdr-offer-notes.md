# Analysis — Offering G7250-P2 to the openHPSDR community: board id and host-visible differences

- Date: 2026-12-11
- Requested by: ON8ST, relayed by the openg7250 session ("explore offering the firmware to the
  openHPSDR community (TAPR, github.com/TAPR; openhpsdr.org)"). Public sources only; nothing was
  sent anywhere.
- Status: exploration, no decision. Board type 200 is decision 0002 (accepted 2026-11-19), which
  already plans a notice to the openHPSDR project (0002, Consequences, "Informing openHPSDR").

## Sources and how they were read

- [THETIS] TAPR/OpenHPSDR-Thetis, branch `master`, HEAD `619b13f3d57b` (2023-07-09, v2.10.0):
  `Project Files/Source/Console/enums.cs` (enum `HPSDRHW`) and
  `Project Files/Source/Console/HPSDR/NetworkIO.cs` (`Discovery()`, `initRadio()`). This
  repository has had no commits since 2023; later Thetis releases are developed elsewhere and
  were not read.
- [PIHPSDR-DL1YCF] dl1ycf/pihpsdr, branch `master`, HEAD `7060cabd45d3` (2026-12-09):
  `src/discovered.h`, `src/new_discovery.c`, `src/old_discovery.c`.
- [PIHPSDR-G0ORX] g0orx/pihpsdr, branch `master` (commit not recorded): `discovered.h` only.
- [ORION2-FW] TAPR/OpenHPSDR-Firmware, branch `master` as fetched 2026-12-11 (commit not
  recorded), folder `Protocol 2/Orion_MkII (ANAN-7000DLE-8000DLE)/source/`: `Orion.v`,
  `General_CC.v`, `High_Priority_CC.v`, `Rx_specific_C&C.v`, `Tx_specific_C&C.v`,
  `CC_encoder.v`, `byte_to_48bits.v`, `receiver2.v`, `Ethernet/sdr_send.v`,
  `Ethernet/sdr_receive.v`, `Ethernet/network.v`. GPL-3.0: read for behaviour only, nothing
  copied; the statements below are paraphrases. Prebuilt images there are v2.2.15; `master`
  holds 2026 changes (v2.2.16 archive) that radios in the field may not run.
- [P2] the Protocol 2 document as cited by the spec (B1.3). The P2 document copy in
  [ORION2-FW] `Protocol 2/Documentation` (v4.4) was not re-read for this note.
- Spec: Table B3-1, B3.4, B7, B9.2, Annex X1 (D1–D33), Annex X2, decision 0002.

The three host and firmware sources were read through a fetch agent of this session (raw
GitHub files, no line numbers); facts marked "not verified" were not checked in the source.

## 1. Board type 200 in the hosts' board-id lists

| Host | Ids it names (wire value: name) | Unknown id | 200 |
|---|---|---|---|
| Thetis [THETIS] | `HPSDRHW`: 0 Atlas, 1 Hermes, 2 HermesII (ANAN-10E/100B), 3 Angelia (ANAN-100D), 4 Orion (ANAN-200D), 5 OrionMKII (7000DLE/8000DLE), 10 Saturn (ANAN-G2); 999 Unknown (internal, never set from the wire). No Hermes Lite entry. For P1, byte 10 is remapped (0 Atlas, 1 Hermes, 2 HermesII, 4 Angelia, 5 Orion, 10 OrionMKII); for P2, byte 11 is cast as is | not rejected: the raw value is kept as an undefined `HPSDRHW` and the radio is listed; what the rest of Thetis does with it is not verified | free |
| piHPSDR [PIHPSDR-DL1YCF] | P1 byte 10: 0 Metis, 1 Hermes, 2 Hermes2, 4 Angelia, 5 Orion, 6 Hermes Lite, 7 Ozy, 10 Orion2, 20 G2E, 100 STEMlab, 101 STEMlab Z20. P2 byte 11, stored as 1000 + id: 0 Atlas, 1 Hermes, 2 Hermes2, 3 Angelia, 4 Orion, 5 Orion2, 6 Hermes Lite, 10 Saturn, 11 Saturn2, 20 G2E. Internal only: 506 and 1506 (HL2), 2000 (SoapySDR) | listed as "Unknown", range 0–30.72 MHz (P2) or 0–61.44 MHz (P1) | free (P2 200 becomes internal 1200, unused) |
| piHPSDR [PIHPSDR-G0ORX] | P2 ids 0–6 raw (Atlas … Hermes Lite), no Saturn or G2E; 1006 HL2 and 2000 SoapySDR internal | not read | free |

Findings:

- Of the values 11 to 253, the hosts read use only piHPSDR's 11 (Saturn2, P2), 20 (G2E, P1 and
  P2), 100 and 101 (STEMlab, P1). Board type 200 is free in all three, which confirms 0002's
  choice; the risk 0002 names (a later assignment of 200) is unchanged.
- [P2] lists 0–6 and 10, with 7–9 reserved (0002). Two hosts use ids [P2] does not list:
  piHPSDR's 11 (Saturn2) and 20 (G2E). The project's own list therefore already lags its hosts;
  a notice from us should name 200 to both the document and the host maintainers.
- Neither host refuses an unknown board: a stock Thetis or piHPSDR lists a G7250, as B4.11
  expects ("Host that does not know board type 200"). piHPSDR gives it a 30.72 MHz range;
  Thetis's handling after discovery is not verified and needs a test before any claim.

## 2. Where G7250-P2 differs from Protocol 2 as the Orion MkII firmware implements it

Only what a P2 host would notice. "Orion MkII" is [ORION2-FW] `master`; where its behaviour
changed in 2026 this is said.

### Discovery

| Item | Orion MkII | G7250 (spec) |
|---|---|---|
| Byte 11 board type | 5 | 200 (0002) |
| Byte 12 protocol | 44 | 44 (Table B3-1) |
| Byte 20 DDCs | 8 | 1 (0004) |
| Byte 21 | 1 (phase word; the firmware reads no flag) | 1, phase word, fixed scale (B3.8) |
| Byte 23 | beta version, 16 in `master` | 0 for a release, non-zero for a beta build (Table B3-1) |
| Reply while running | `master` (2026): answers the requester with 3; older images: no reply | answers 3 to a non-owner and while level 2 is active, 2 to the owner, rate-limited (B3.4; D23, D25) |
| Erase, Program, reset FPGA | supported (byte 4 = 4, 5, 6) | ignored without reply; updates only over management (D12). Programming tools that use them do not work |

### Ports and session

- **Port relocation.** Orion MkII honours every port of General bytes 5–22 (with a per-byte
  default: a 0x00 byte becomes the default's byte). The G7250 honours only zero or the default
  value and keeps the default otherwise, with `LINK_STATUS` bit 17 (D22, D21).
- **Host identity and takeover.** Orion MkII latches the host address while not running. The
  G7250 identifies the owner by IP address and source port, ends the session of the old owner
  on a takeover and drops the arm (D5, D6); P2 only from the radio's subnet (D29); DUC I&Q only
  from the owner (D24); per-source answer limits (D25).
- **Watchdog.** Orion MkII: with General byte 38 bit [0] set, a timeout of 250 000 000
  receive-clock counts (about 2 s at 125 MHz), fed by almost any incoming UDP packet (reading of
  the agent, not verified by simulation); on timeout run and PTT clear. G7250: the [P2] 1 s
  watchdog, fed only by C&C packets (D11, C6), forced on while armed (D4), and 100 ms while
  keyed (D7). A host that sends C&C less than once a second, relying on I&Q to keep Orion MkII
  alive, loses its G7250 session.
- **Link speed.** Orion MkII has no rule; the G7250 starts no stream below 100 Mbit/s (D15).
- **Register port 7250.** Not in Orion MkII. A standard host sees packets from port 7250 only as
  the `TAKEOVER` notice (D2, D5), which it is expected to drop by source port.

### Receive

- **DDCs and rates.** Orion MkII: 8 DDCs, rates 48–1536 kHz, any other rate silently 48 kHz;
  DDC0/1 sync only. G7250: one DDC, a contiguous subset of the [P2] rates, an unoffered rate or
  size refused with the reason in `STREAM_STATUS`, never clamped (0004; D13). A host that asks
  for a rate the G7250 does not offer gets no stream instead of 48 kHz.
- **Rate change.** Orion MkII has no flush (its changelog says sync is lost unless the host
  stops run first). G7250: no packet holds samples of two rates, with the skip rules of B11.7.
- **Time stamps.** Zero in both (Orion MkII never advances its register; G7250: not offered,
  bytes 4–11 zero, 0004).
- **DDC audio (port 1028).** Orion MkII plays it; the G7250 has no socket (D1): host audio to the
  radio's speaker is silent.
- **Microphone.** Orion MkII: 64 samples per packet at 48 kHz. G7250: only if HIS-17 allows
  (0004), none in this version.
- **Wideband.** Orion MkII: fixed 1024-byte packets whatever General bytes 24–25 say, byte 27
  interval, TPDF dither added (2026). G7250: fixed 512 / 16 bit / 50 ms / 8 packets, other values
  refused (D14); counter 0–7 per frame (C16), as Orion MkII resets per frame.

### Transmit

- **Arm.** Orion MkII keys on High Priority byte 4 bit [1] (with PA enable in its Alex word). The
  G7250 keys only after the token arm, with a declared `TX_MODE_CLASS`, on a 0→1 edge, and only
  with General byte 58 bit [0] set (D3, D9, D10, D30). A stock P2 host never transmits on a
  G7250; this is the largest difference a host will see.
- **Keyed limits.** G7250 only: DUC underrun unkeys (D8), CWX key-down capped at 1 s (D26), key
  waits for relays to settle (D27), stale High Priority packets discarded (D28; Orion MkII
  counts sequence errors and reports them in status bytes 32–35 instead).
- **Alex words.** Orion MkII drives its filters and relays from High Priority bytes 1428–1435
  (in `master` with a separate TX relay word at 1428–1429). The G7250 ignores bytes 1404–1435
  and General byte 59: its own front end chooses filters and relays (Table B7-2; 0005). A host's
  antenna and filter choices have no effect.
- **DUC.** Both 192 ksps, 24-bit (0004). Orion MkII ignores the DUC-specific rate bytes; the
  G7250 refuses a DUC rate or size it does not offer (D13).
- **Open collectors and user outputs** (High Priority 1400–1402): driven by Orion MkII, ignored
  by the G7250 (D18).

### Status (High Priority to the host)

| Item | Orion MkII | G7250 |
|---|---|---|
| Rate | 200 ms idle (50 ms before 2025), 1 ms under PTT or overload, at once on an input change; only while running | at least every 50 ms in RUN (B9.4) |
| Bytes 14–15, 22–23 power | filled from Alex 0 | always filled, raw, from the PA coupler (D19) |
| Conversion | constants of board 5 | this unit's constants from the capability record (D20); a host using board 5 constants shows wrong watts |
| Bytes 31–36 | 32–35: count of the host's sequence errors (not in [P2]) | 31–32, 35–36 DDC and DUC buffer depth; 33–34 zero (B9.2) |
| Bytes 39–42 | ADC0 and ADC1 peak (2026) | 39–40 ADC0 max, 41–42 zero (C14) |
| Bytes 51–59 | user ADCs and digital inputs | zero (B9.2) |
| Byte 4 bit [7] | keyout (2025) | 0 |

## 3. What an offer would need (for ON8ST; no decision)

- The 0002 notice: board type 200 to the [P2] document's maintainers and to the Thetis and
  piHPSDR maintainers, as both read byte 11 directly.
- A host change for TX: no stock host can arm (D3, D9). Host support means the arm handshake,
  `TX_MODE_CLASS`, the capability record and its power constants; the receive side works with a
  stock host within the offered rates (B4.11).
- Before any claim that Thetis lists and receives from a G7250: a test with a stock Thetis, as
  its handling of an undefined board id after discovery was not read.
- Licence: the firmware's own licence (analysis/licence-owner-decision.md) is unaffected; nothing
  of [ORION2-FW] was copied.
