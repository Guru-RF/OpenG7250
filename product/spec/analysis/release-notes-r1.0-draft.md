# Release notes r1.0 — first draft

> **Update 2026-12-05:** ON8ST accepted every proposed decision 0084–0115 as the answer sheet
> recommends (spec/draft bc0335a; (a) throughout, except 0094 (b), 0113 (c), 0114 (b), 0115 (a)),
> and the 14 emulator tests are numbered (T-A3-E01..E09 → T-A3-69..77, T-B10-E01..E05 →
> T-B10-49..53). Where this file calls those decisions or tests "proposed", they are now accepted
> and in force; the proposed Annex P encodings are in Table P-1.

- Status: analysis, 2026-12-01; a first draft, not a release. Corrected the same day after fw's
  check against the firmware as built (S1–S7). Changes nothing normative. r1.0 is
  not built or tagged, and its version, date and contents are ON8ST's to fix. Where these notes
  depend on a decision that is still proposed (0084–0112), they say so.
- Sources: the spec at spec/draft c236877 (header, part A, part B, Annex P, Annex X1);
  design note §6; `product-handover.md`; `analysis/m3-evidence.md` and `analysis/m4-evidence.md`
  (sections 7 and 8, and 4: what is not shown); `analysis/measured-values-p-rx-2-p-sen-p-pwr-2.md`;
  `analysis/measurement-protocols.md`.

## 1. What r1.0 is

Firmware for the **main unit** of the Xiegu G7250, replacing its stock firmware. The controller
(head) keeps its stock firmware (0023). r1.0 contains milestones M1 to M5, transmit included
(design note §6; 0036). On the radio, transmit is enabled only once the unit's Annex P values
are measured (0036; Annex P, freeze rule), and r1.0 as built has no run-time path to enable it
from them: transmit stays locked on every unit (section 4.2).

### 1.1 What it does

- **Level 1: G7250-P2, openHPSDR Protocol 2** (0016), board type 200 (0002). Found by standard P2
  discovery. A P2 host that knows board type 200 reads the capability record (B4) and the G7250
  register map (B8).
- **Receive (M1):** one DDC (DDC0) at 48, 96 and 192 ksps, and 384 ksps once the SPI link to the
  network controller is shown fast enough (P-NET-1; B6). 24-bit samples, Big-Endian (B6.3).
- **Control and telemetry (M2):** frequency, filters and the standard P2 fields; G7250 functions in
  the register map (0005); forward, reverse and exciter power and supply in the High Priority status
  as raw words with this unit's constants in the record (B9.3); G7250 telemetry registers (B9.5);
  wideband data, 4096 samples at 20 frames/s (B6.10). Until the unit's calibration set holds
  P-SEN-1, the record carries the firmware's built-in placeholder constants (on fw/v2: *N* 4095,
  one set), not this unit's. Its constants appear in the record only from the session after the
  set holds P-SEN-1, in the encoding of 0095 (proposed). Until then a host's power and supply
  readings are not this unit's, and `SENSOR_VALID` keeps them invalid (fw's check, S7).
- **Watchdog and safety (M3):** one owner per session, identified by IP address and port (A2.2);
  host loss, takeover, reset and every limit lead to the specified safe state (A3, B5.6); safety
  timing does not depend on network load (A3.10).
- **Transmit (M4):** an explicit arm with a token (B10.2), the P2 transmit bit, TX I&Q at 192 ksps
  and 24 bits (B10.6), drive level, and the limits of Table A3-2. A host must declare its TX mode
  class before arming (B10.3). Arming is refused with `NOT_CALIBRATED` until record `tx` bit 4 is
  1 (A1.12 item 3).
- **Management channel (M5):** its own UDP port, 7251 (A1.3). It provides identification, HMAC
  authentication with a first-secret window (A1.10), configuration (A1.6), the log (A1.7),
  statistics, the calibration set (A1.12), and firmware update in two slots with a trial boot and
  rollback (A1.8). The reference client is g7250ctl (0037).
- **Network:** 10/100 Mbit/s Ethernet (B2.2). DHCP with an IPv4 link-local fallback is the factory
  default, and a static address can be set (A1.11; 0035).

### 1.2 What r1.0 does not do

- Level 2 (TCI, part C): waits for gate G6 (0011).
- The local PTT and KEY inputs on the main unit are not used (0030).
- No audio through the main unit's codec (0031); no P2 DDC audio stream to the radio, port 1028
  (0017).
- No standalone operation of the controller while level 1 runs (A3.7).
- Package signatures: the signature field of the update header is reserved and empty in this
  version (A1.8).
- No confidentiality on the management channel (A1.10, S6).

## 2. The decisions it rests on

- Spec version 1.0 (tag `spec-v1.0`, 2026-11-21) applies decisions 0001–0066, all accepted by
  ON8ST.
- After 1.0: 0067–0083, accepted by ON8ST between 2026-11-22 and 2026-11-27, listed under "After
  1.0" in `spec/CHANGELOG.md`. A spec version that holds them is ON8ST's to tag before r1.0.
- **Accepted on 2026-12-05:** 0084–0115 (`analysis/decision-sheet-0084-0112.md`; spec/draft
  bc0335a), with 0114 (b) and 0115 (a) shaping r1.0's scope. Those that shape r1.0 most:
  - on transmit, 0084–0091, 0107 and 0108;
  - on the evidence that closes M3 and M4, 0092, 0093 and 0109;
  - on Annex P and the calibration, 0094–0097, 0102, 0105, 0106 and 0112;
  - new registers and commands, 0098–0101;
  - the network, 0110 and 0111.
- Key decisions by area:
  - board type and capability record: 0002, 0003;
  - streams and rates: 0004;
  - control and telemetry: 0005, 0006;
  - watchdog and safety: 0007;
  - management channel: 0008;
  - two levels: 0011;
  - unknown hosts receive only: 0015;
  - P2 instead of P1: 0016;
  - installation and return to stock: 0024, 0025, 0028;
  - the v1.0 freeze choices: 0035;
  - transmit in r1.0: 0036;
  - the receive frame from factory calibration: 0060.

## 3. Known limits

### 3.1 Values that need the radio (Annex P)

Every unit starts with safe placeholders (Table P-1), and these hold until its values are
measured:

- **Transmit is locked** until every parameter of the freeze rule is set: groups P-RF, P-PWR,
  P-SEN and P-TIM, and P-RX-2, P-TX-1, P-ATU-1, P-ANT-1 and P-SYS-9. 0096 (proposed) leaves
  P-SEN-5 out, and 0102 (proposed) adds P-SEN-6. Until then record `tx` bit 4 is 0 and every arm
  gets `NOT_CALIBRATED`.
- **DDC0 is not offered** until P-RX-2, the FPGA configuration frame, is set for the unit from its
  factory calibration and confirmed by T-B6-28 (Annex P "P-RX-2 route"; 0060). It also needs
  the FPGA bus timing (set-up, strobe width, turnaround, which Table P-1 names under P-RX-2) to be
  cleared in the HIS: [HIS] HIS 80 leaves it open, to be shown by the logic-analyser capture of
  HIS 90 (F4-Q1). After that,
  reception depends on P-RF-1 and P-RF-5: a weak or silent DDC0 is possible and is not an error.
- **ATU and antenna:**
  - the ATU stays in bypass and `ATU_STATE` reads 5 until P-ATU-1 (0032);
  - the antenna cannot be selected until P-ANT-1.
- **384 ksps** is offered only once P-NET-1 shows a fast enough SPI link (about 17 MHz is seen in
  use; 50 MHz is needed).
- **Return to stock over the network** is not in r1.0 as built: the firmware has no streaming
  installer, so a foreign `UPDATE_BEGIN` gets 56 whatever F1 shows. The spec closes it with 56
  only until F1 has shown P-SYS-5 (A1.8a item 3, "Gate"), so once F1 passes, r1.0 differs from
  A1.8a item 3 unless ON8ST decides to build the installer (section 5).
- **The first key on the radio** waits until P-SYS-1 is shown or a mitigation is decided (0093,
  proposed).
- The measurement days that set these values follow `analysis/measurement-protocols.md`, with a
  measurement build that is never a release (0105, proposed).

### 3.2 What the tests have not shown

From `analysis/m3-evidence.md` section 8 and `analysis/m4-evidence.md` section 4. Each item is
either shown later (on the emulator or the radio), or accepted as not shown by ON8ST when M3 or M4
closes (0092 item 3, 0109 item 3, both proposed):

- **The KEY input:** not in v1.0 (0030); the tests run their CWX half.
- **The receiver:** the frequency in use after a DUC0 retune (T-A3-08), on the radio only.
- **Filter time constants and the PA's time course:**
  - a temperature spike shorter than the PA filter (T-A3-12, P-SEN-4);
  - forward power still over the bound 200 ms after `REDUCE` (T-A3-02);
  - AM and PEP settling (T-B10-06);
  - zero samples during an underflow (T-A3-57, T-B10-32);
  - the trailing ramp at a PTT release (T-B10-34).
- **The controller:** an ANT or ATU press on the controller (T-A3-10).
- **A second bench host:** DUC I&Q from another address (T-B10-21); a tune cycle ended by a
  takeover (T-B10-30).
- **Not modelled:**
  - row 13 of Table A3-1, a TX path found not blocked (T-A3-01);
  - a PTT packet that crosses the arm confirmation (T-B10-04).
- **Radio only:** the fault counters kept over a reset (T-A3-60, P-SYS-9).
- **Coverage:** 14 sections of A3 and B10 are judged on the reference model and the radio, not yet
  on the emulator (`analysis/coverage-audit-m1-m5.md` section 3).

### 3.3 Notes for hosts

- A generic P2 host that does not know board type 200 receives only. It cannot transmit, because
  TX needs the arm (0015). It has no constants for this unit and may show wrong power and supply
  values (B9.3).
- On a link below 100 Mbit/s no stream starts. The radio answers with `LINK_STATUS` and
  `STREAM_STATUS` (B5.8). Which reason each stream byte then carries is proposed in 0110.
- The radio takes P2 control (C&C, DUC I&Q and register packets) only from its own subnet (B11.15;
  fw/v2 2626c4f enforces it). A host behind a router can find it and use the management channel's
  identification, but cannot open a session or change its address. It needs a bridged link. While
  the radio is on a link-local address, 0111 (proposed) counts every source on the link as inside
  (fw's check, S6).
- A host must send all C&C packets of a session from one UDP port. A new port is a new host and
  takes over (A2.2).
- A persistent C-3 limit of 0 W written for 50 MHz before P-PWR-2 stays in force after a build that
  holds the real 50 MHz value (0079, "Cost"). Set it again after the update.
- The differences from standard P2 are listed in Annex X1 (D1 to D33).

## 4. Install and restore

### 4.1 First install (stock to r1.0)

1. **Before the first flash:** drill F1 must have shown that the vendor bootloader starts an image
   of this firmware, and that the vendor path can put the stock firmware back into an empty
   application area (P-SYS-5; HIS-19). r1.0 is not installed on a radio before F1 has passed.
2. **Keep the stock image yourself.** This project ships no stock image (A1.8a item 10). The owner
   keeps their own copy for a later return.
3. **Install through the controller,** using the vendor's documented update path (USB drive and
   update menu; [HIS] HIS 15), with the r1.0 image (boot stage and first slot) in the form that
   path accepts (A1.8a item 9). This is the only step that needs the controller.
4. **Set the management secret.** After the first install the radio has no secret. A
   first-secret window of 300 s of uptime opens from the moment the network is up (not from
   power-on), and a restart before it has run out opens a fresh one (A1.10). Set the secret
   with g7250ctl at once. Anyone on the LAN during the window can claim the radio (0008, S3).
5. **Check:** discovery shows board type 200; identification shows the firmware version and no
   calibration set; the record shows `tx` bit 4 = 0.

### 4.2 Calibration (once per unit)

The unit's values are measured on the measurement days (`analysis/measurement-protocols.md`) and
written as its calibration set with `SET_CALIBRATION` (A1.12). Values that are the same for every
unit (board values) come with the build instead (0094 (b), proposed).

**r1.0 as built does not unlock transmit from the set.** Its TX calibration is fixed when the
firmware is built, and record `tx` bit 4 is never set at run time. The run-time TX path, which
would read the stored set and set bit 4 from the next session (A1.12 item 3), waits on ON8ST
(fw PLAN 33). So r1.0 keeps transmit locked on every unit, and these notes promise no run-time
calibration; where the spec asks for it (A1.12 item 3), r1.0 differs from the spec until ON8ST
decides (section 5). The set can still be written, read and kept.

**Read the calibration set (`GET_CALIBRATION`) and keep a copy.** A return to stock loses it
(A1.12 item 2).

### 4.3 Updates (r1.0 to a later image)

Over the management channel with g7250ctl, no controller (A1.8; 0025):
- send the package for the slot that is **not** running (0071): a package for the running slot
  gets 63 and nothing is written (T-A1-67). `IDENTIFY` tag 23 names the running slot;
- the new image goes into the other slot and is checked (hardware id, CRC-32 per block, SHA-256);
- it then starts as a trial. It confirms itself once it meets the self-confirmation criterion
  (0044); until then every arm is refused with `MAINTENANCE` (B10.2 item 3), and a trial that is
  not confirmed rolls back to the previous image;
- an older image needs the downgrade flag;
- an update is refused while TX is armed or keyed.

The configuration, the calibration set and the management secret are kept. No new first-secret
window opens: it opens only in factory state and after a factory reset (A1.10).

### 4.4 Return to stock

- **Not in r1.0 over the network.** r1.0 has no streaming installer: a foreign `UPDATE_BEGIN` gets
  56 whatever F1 shows (section 3.1). The return to stock goes through the controller only
  (0114, accepted; A1.8a item 3 names it).
- **Through the controller:** the vendor's update path stays intact, and r1.0 never writes the
  vendor bootloader or the option bytes (A1.8a item 1). It is the one way back in r1.0, and the
  recovery path.
- Read and keep the calibration set first: a return to stock loses it (A1.12 item 2).
- **A later re-install of r1.0** goes through the controller again (A1.8a item 9). It may reset the
  persistent C-3 limits, and the owner sets them again (Table A1-4; 0072).

## 5. Open for ON8ST before r1.0

- The decisions 0084–0112 and the open points of the measurement protocols (O1–O6).
- The spec version that r1.0 implements (1.0 plus 0067–0083 and the accepted proposals).
- The closing of M3 and M4 (0092, 0109).
- Drill F1 (P-SYS-5) before the first flash, and P-SYS-1 before the first key (0093).
- **Where r1.0 as built differs from the spec** (fw's check of this draft, 2026-12-01):
  - no streaming installer, so there is no return to stock over the network: A1.8a item 3 asks for
    it once F1 has passed. Either it is built, or the spec or the release names the deviation;
  - TX calibration fixed at build time, and `tx` bit 4 never set at run time: A1.12 item 3 asks
    for bit 4 from the stored set. Either the run-time TX path (fw PLAN 33) is built, or the
    deviation is named.
