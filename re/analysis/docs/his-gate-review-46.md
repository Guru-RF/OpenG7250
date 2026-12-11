# HIS gate review 46 — the website's hardware statements (openg7250-website 1de3e12, 929cd67)

Asked by openg7250 on 2026-12-11, with ON8ST's go, before any further
publish. The pages are openg7250-website at:
- site-start-set 1de3e12, `site/`;
- deploy-preview 929cd67, `site/preview-5c76dee0fc4c3852/`, which is live
  under openg7250.com/preview-5c76dee0fc4c3852/.

Both commits have the on8st noreply address as author. The two sets' page
texts are identical once navigation is left out (checked with diff). The
pages and their extracted text are in `.work/clean-room/r46/`, made by
`extract.py`. Each statement was judged against his/next d3da8b9e and the
public sources.

| Where | Statement | Source | Result |
| --- | --- | --- | --- |
| architecture.html IF1 | Ethernet, UDP: discovery, session, IQ, management | spec, openHPSDR P2 | pass |
| IF2, drawing EXT1 | link, control unit and main board: "display and keys; **the vendor's path for the first install**" | HIS 70 (USART2 over the CTRL cable, VERIFIED; the wiring HIGH); HIS 15 (the documented update path runs **through the Control**, USB drive and update menu, VERIFIED from the public guide; that the image then travels over the CTRL cable is candidate 1, unproven, with the entry condition unknown) | **L1** |
| IF3 | SPI, processor and Ethernet controller | HIS 40 (SPI6 to the CH394, VERIFIED) | pass |
| IF4 | analog (ADC): forward and reflected power, PA current and temperature, supply voltage | HIS 85 "ADC1 metering inputs (VERIFIED pins)": forward and reflected detectors, PA supply current, PA temperature (NTC), supply voltage | pass |
| IF5 | parallel bus, IRQ, processor and FPGA: IQ samples, receive and transmit | HIS 80 (D0–D7, STB, CMD, DRDY on EXTI10; 0x04 RX read, 0x03 TX write) | pass |
| IF6 | SPI, two buses: PA bias and drive on one; RF relays and antenna tuner on the other | HIS 85 (SPI2 PA DAC: drive channel 1, bias 2, 7, 8; SPI1: chains A and B, ATU latches) | pass |
| IF7, drawing HW5 | UART, processor and "**serial port**": the debug console's log lines | HIS 90 and 15: the Main debug console is USART1 (TX PB6, RX PB7, VERIFIED). A reachable port or header on the board is **not known**. | **L2** |
| drawing HW3 | FPGA: "receive DDC", "transmit DUC" | HIS 80: DDC0 and receive tuning words (MEDIUM); the 0x03 TX I/Q write; offset 19 most likely the transmit path (HYPOTHESIS). The sheet says "hardware: functional roles" | pass, as functional roles |
| drawing SW2 | "register map" | the P2 register map of the spec | pass |
| drawing | Internal flash: "vendor bootloader (kept) · boot · slot A · slot B · store" | HIS 10 and 15 (vendor bootloader in sector 0, 0x08000000–0x0801FFFF; the application from 0x08020000); boot stage, slots and store are ours | pass |
| faq, how-its-built, index | "never writes the vendor's bootloader or its option bytes, so the vendor's own update path stays the way back to the factory firmware", each time with "checked on the first radio before any release", and on the FAQ "not shown on a radio yet" | HIS 15 rules 1 and 2 (sector 0 and the option bytes untouched); the vendor path documented (VERIFIED); its entry condition unknown, settled at F1 | pass: the hedge covers the open entry condition |
| faq | "power limits per band" | spec C-3 limits per band | pass |
| status.html | "a crash after a long erase of the flash memory" | our firmware fault on the emulator (T-A1-85, fixed in 7ceae91b and d3d8433c); a flash erase stalling fetches is public (RM0468) | pass |
| how-its-built | the clean-room text: the gate "passes on hardware facts only, such as parts, buses and electrical values"; a fact resting only on the emulator is a model check | the process as run | pass |

No page names a part number, pin, register, address or stock behaviour (a
sequence, timing, value or format). The drawings name functional roles
only.

## Lines to change

- **L1 (IF2 on architecture.html, and EXT1 in both drawings):** "the
  vendor's path for the first install" puts the image on the link. HIS 15
  gives only that the vendor's documented update runs through the control
  unit, from its USB drive and update menu (public guide). That the image
  then crosses the CTRL link is a candidate, not a fact. Suggested text for
  IF2's "Carries": "display and keys; the vendor's update runs through the
  control unit (its public update guide)". Optionally add "OpenG7250 leaves
  this link untouched", which is true (HIS 70: no transmit on it). For EXT1
  "first-install path", write "vendor update path" or keep it as is: EXT1
  names the control unit, not the link.
- **L2 (IF7 and HW5):** "serial port" suggests a connector, and HIS does not
  know whether one is reachable. Write "processor and debug console" (IF7)
  and "Debug console · log lines, radio day" (HW5), or "debug UART".

**Not cleared as is: L1 must change, L2 should.** Everything else passes as
written. A diff check of the edited pages is enough.

## Diff check of the edits, 1de3e12..0089d31 and 929cd67..d512c0b

One commit on each branch, with the on8st noreply address as author and
committer, each changing 3 files (+7 −7). The same edits are on both
branches.

- **L1:** IF2's "Carries" now reads "display and keys; the vendor's update
  runs through the control unit (its public update guide); OpenG7250 leaves
  this link untouched". That is HIS 15's documented path and HIS 70's rule.
  EXT1 in both drawings says "vendor update" in place of "first-install".
- **L2:** IF7 is now "processor and debug console". HW5 is "Debug UART" in
  both drawings, and the alt text says "a debug UART".

`git grep` on both commits finds no "serial port" and no "first install"
left under site/. Nothing else changed.

**openg7250-website 0089d31 and d512c0b: CLEARED.**
