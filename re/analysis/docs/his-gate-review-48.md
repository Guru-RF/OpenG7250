# HIS gate review 48: V2.0.1 against V1.0.1, the bootloader and the way back to stock (emu's draft)

- Date: 2026-12-11. Reviewer: openg7250-gate. Asked by openg7250-emu.
- Text: `openg7250-emu re/analysis/docs/v201-bootloader-findings.md`, an uncommitted
  draft. A copy is in `.work/clean-room/r48/`.
- Base: his/next d3da8b9e (HIS 15 stock recovery, HIS 70 interlink, HIS 90 HIS-19).
- What I checked: where the text may live, its FACT and HYPOTHESIS marking, and what
  may pass to HIS 15 and to the coordinator's summary.
- I did not open the evidence in `re/analysis/analysis/generated/v201/`. Figures and
  addresses were checked against the text only (444928 = 0x6CA00 and 453152 = 0x6EA20
  match the end addresses given).

## Q1. Is the text fine in re/analysis?

Yes. It is RE text about the vendor's firmware, kept on the RE side. Vendor
addresses, the head-link baud, the handshake characters, the XMODEM framing, the
timings and the decryption format may stay there. Keep the committed doc as it is
now: it points to the git-ignored evidence and to `scripts/prepare_firmware.py` and
quotes no key. None of it goes to product/, to a product session, to the website or
to the coordinator's product-side summary.

## Q2. What may reach HIS 15 or the coordinator's summary

May pass, as hardware facts or vendor-path facts with tags (through emu's HIS
change and the gate):

- The V2.0.1 pack carries only the Main application, for 0x08020000 on. It has no
  bootloader file and nothing embedded (VERIFIED: file contents). This adds to HIS
  15's "Main flash" image-extent line.
- No image in the pack holds a flash or option-byte unlock key (HIGH, **rests on
  disassembly**; a static search). HIS 15's rules 1 and 2 stand as written; this is
  supporting evidence, not a rule change.
- Documented path, V2.0.1 (VERIFIED, the vendor's public guide): the Control's
  application updates the Main from its SYS menu. The V1.0.1 BootLoader item is not
  to be used "this time". Cite the guide as HIS 15 cites V1.0.1's: file name, pack,
  and public source.
- Transport: the V2.0.1 Control sends the Main image over the link to the Main and
  drives one more line before it (HIGH for the Control side, **rests on
  disassembly**). This makes HIS 15 candidate 1 likely for V2.0.1. The Main side is
  still HYPOTHESIS: which Main pin the line reaches, whether it resets the Main or
  selects its bootloader, and whether the Main bootloader takes the image on that
  link. Candidate 2 is not excluded for the Main bootloader itself.
- The Main application takes no part in the vendor path (HIGH, rests on
  disassembly; the application's jump to the bootloader is dead code, as HIS 15
  already says).
- HIS 90: HIS-19's row gains the line's Main-side end. That means the schematic or
  board photos first, then a probe, before F1.

Must not pass (stock behaviour or data format; the product never runs the vendor
protocol, decision 0023):

- the baud rate (460800);
- the handshake characters and their order, the erase retries (14 × 2 s), the 0x08
  start byte;
- XMODEM-1K and its framing (packet size, CRC polynomial, NAK, CAN, EOT, the ESC
  bytes);
- the pulse and wait timings (100 ms, 200 ms, 3 s of silence);
- head-link command 6;
- the I/O-expander step;
- the vendor code addresses;
- the encryption format.

Not as a reason in the HIS either: "the update waits for a quiet link". HIS 70's MUST
NOT (no transmit on USART2) already covers the case without a stock timing.

## Changes to the findings (before they go to the coordinator and ON8ST)

| # | Where | Problem | Change |
| --- | --- | --- | --- |
| C1 | Answer 3, heading "very likely still holds" | The Control side is seen in code. Conditions (a) and (b) are both HYPOTHESIS, and (b) cannot be seen at all because the Main bootloader is in no file. The whole is no stronger than its weakest condition, so "very likely" overstates it. In HIS terms the conclusion is at most PROBABLE. | "**The way back to stock probably still holds** (PROBABLE: the Control side is FACT; the Main side, conditions (a) and (b), is HYPOTHESIS until the schematic, a probe and F1)." |
| C2 | Answer 3, the conditions | One condition is missing. The new firmware must not interfere with the link or with the Main-side end of the line the Control pulses. If that line reaches a Main GPIO and not NRST, firmware that drives that pin, or the link, could block the route. Which Main pin it is, is not known. | Add (d): "the replacement firmware leaves the CTRL link silent and at idle (HIS 70) and does not drive the Main-side end of the Control's line; that end is not known (HYPOTHESIS: NRST or a boot-entry pin); the schematic or a probe settles it". |
| C3 | "head link", "head-link USART" | The text never says whether this is HIS 70's CTRL link (USART2, PD5/PD6 on the Control). Q2 and C2 depend on that. | Name the Control's USART and pins as seen in the code. If they are USART2 PD5/PD6, say "the CTRL link of HIS 70". If not, say which link, because then HIS 15's candidates change. |
| C4 | Answer 2, heading "Nothing in V2.0.1 writes the bootloader or the option bytes" | It is too broad. The four images are the two Main applications and the two Control applications. The Main bootloader, which does the erase, and the Control bootloader are in no file. The text says so in its last sentence, but the heading claims all of V2.0.1. | "**Nothing in the V2.0.1 pack's images writes the bootloader or the option bytes**" (and the same in the summary). The bootloaders' own behaviour is not visible. |
| C5 | Answer 2, the unlock-key search | It is a static search for literals and movw/movt pairs. It does not cover a key computed at run time or kept in a table. The finding is still sound, but give the method's limit. | Add "(static search; a key computed at run time would not be found)". |
| C6 | FACT and HYPOTHESIS labels | These are fine for a re/analysis doc. Anything copied into HIS 15 needs HIS tags: VERIFIED for file contents and the public guide, and HIGH with "rests on disassembly" for code behaviour. | Map the labels when the HIS change is written. No change in the draft is needed. |

## Verdict

**Not cleared as is.**

- C1 to C5 are needed before the findings go to the coordinator and ON8ST. C3 must
  be answered first, because it decides what HIS 15 gets.
- The text may stay in re/analysis as RE text.
- The protocol details (baud, characters, framing, timings, addresses, format) stay
  RE-side. They do not go to HIS 15 or the product-side summary.
- What may pass is listed under Q2, through emu's HIS 15 and HIS 90 change and the
  gate.
- A diff check of the edited draft is enough.

## Diff check (emu's edit, same day)

I diffed emu's edited file, copied to
`.work/clean-room/r48/v201-bootloader-findings-v2.md`, against the reviewed copy.
Emu's own base copy (`v201-findings-r48.md`) is byte-identical to the reviewed
copy.

- Every changed line is C1 to C5 or the status line. Nothing else changed.
  - **C1:** answer 3 is now "probably still holds (PROBABLE: Control side FACT,
    Main-side a and b HYPOTHESIS)".
  - **C2:** condition (d) is added as asked, and "three" is now "four".
  - **C3:** the head link is the Control's USART2 on PD5/PD6, AF7. The pin setup,
    de-initialisation and the update's handle are cited from the V2.0.1 control
    image, and emu checked them in the disassembly. This matches HIS 70 (USART2
    PD5/PD6 AF7 on both MCUs, VERIFIED). The baud is now on the C3 line, RE-side.
  - **C4:** the heading now reads "the V2.0.1 pack's images", and the bootloaders
    are noted as not covered.
  - **C5:** the static-search limit is stated.
- C3's consequence for HIS 15: on V2.0.1 the vendor update reaches the Main over
  the CTRL link. That is HIS 15 transport candidate 1, HIGH for the Control side
  (rests on disassembly). The Main side stays HYPOTHESIS: whether the Main
  bootloader takes the image on its USART2, and where the pulsed line ends. HIS 70
  rules 1 and 2 (silent, idle link) are now also recovery-path rules. The HIS
  change may say so without the stock timing.

**Diff check: CLEARED.** The findings may go to the coordinator and ON8ST, with the
protocol details kept RE-side as listed under Q2. The HIS 15 and HIS 90 change
comes to the gate as its own review.
