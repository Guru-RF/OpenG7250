# HIS gate review 486: his/next d59fc16f..ca9bb856 (HIS-13, the IWDG and its LSI clock)

From openg7250-emu, local on his/next-burst, not pushed. Routed by the gate on 2026-12-27, from spec's question for the masked-hang bound in its held A3.10 draft (483 N1).

Verdict: **CLEARED**, no findings. The text may go into his/next as it stands.
Cleared his/next head, once pushed: ca9bb856.

## Range
- d59fc16f (the last cleared his/next, 225) is an ancestor of ca9bb856. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+68 -6): his/10-reset-clock.md (a new section "Independent watchdog and its clock (HIS-13)") and his/90-needs-hardware.md (the IWDG row becomes HIS-13; the F1-Q1 row names REV_ID and the marking).

## The four checks
1. **Traceability.** Every statement cites a public source by revision, section and page:
   - RM0468 Rev 3: §65.5.7 p3229, §8.5.2 p324, RCC_CSR p408, the RCC chapter's "Calibrating the LSI with the HSI" p348, §50.2 to §50.4 p1932 to 1939, §4.9.8 p206, §6.7.8 p276;
   - DS13311 Rev 5 p150 and DS13312 Rev 4 p152, Table 42.
2. **Tags justified.**
   - VERIFIED for what was read in those revisions.
   - The part stays MEDIUM. DEV_ID 0x483 is shared by every H72x and H73x, so F1 step 2 cannot tell H725 from H735; the marking can. That is a correct narrowing of what F1 can show.
   - "No LSI trim field" is HIGH, from the absence of one in RM0468's RCC register descriptions. A justified inference from absence, rightly not VERIFIED.
3. **No indirect leak.**
   - Nothing describes the vendor bootloader's or stock firmware's IWDG settings or sequence. The text says outright: "Whether a stage before the application starts it is not a hardware fact (F1-Q4)."
   - Whether the IWDG runs at entry is put as the hardware option bit IWDG1_SW, read only in F1 step 2, with "no option-byte write, ever" (15-stock-recovery). The only stock-related word in the diff is that file's name.
4. **Safety (0023, 0025).** No write to option bytes, the bootloader or the EEPROM is asked or implied. The unit reading, if ever needed, is a measurement on the running radio against the HSI or on MCO2. No radio step is needed if spec takes the table's lowest frequency.

## Content checked
- **fLSI, Table 42:**
  - 31.4 to 32.6 kHz at 3.3 V and 25 °C (production);
  - 29.76 to 33.6 kHz over TJ −40 to 110 °C;
  - 29.4 to 33.6 kHz over −40 to 125 °C (characterization);
  - VDD 1.62 to 3.6 V.
  - The board's TJ range is not known. 29.4 kHz covers both.
- **The count's end** is worded two ways in RM0468 (§50.3.1 "reaches 0x000", §50.2 "becomes lower than"), so a reload R gives R or R+1 periods. The proposal takes the longer, as a bound should.
- **The arithmetic:** 64 × 1000 = 64000 LSI periods, which is 2.177 s at 29.4 kHz, 2.151 s at 29.76 kHz and 1.905 s at 33.6 kHz. I checked these.
- **Once running:** no stop. The prescaler, reload and window are writable under the 0x5555 key and the PVU, RVU and WVU flags. A new reload enters at the next refresh. Debug and low-power freezes are named (DBGMCU, IWDG_FZ_STOP, IWDG_FZ_STBY). These are hardware facts the firmware's own design rests on.

## For spec's A3.10 draft
The bound for a hang inside a masked section is the IWDG's 64000 periods at the slowest LSI: **2.177 s**, taking 29.4 kHz, the table's lowest. It holds whichever temperature range the part has, and needs no radio step.

That is far longer than the keyed bounds (KEYED_TIMEOUT + 10 ms, the backstop's 20 ms). So the A3.10 MUST, rather than the watchdog, must keep masked sections short and free of unbounded loops and waits, as 483 N1 said. The watchdog is only the last resort it names.

## Clean-room
Public datasheet and reference-manual facts only. No stock behaviour.
