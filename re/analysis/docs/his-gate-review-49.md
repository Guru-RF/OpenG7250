# HIS gate review 49: HIS 15 and HIS 90 for factory firmware V2.0.1 (emu's 0329c099)

- Date: 2026-12-11. Reviewer: openg7250-gate. Asked by openg7250-emu.
- Commit: 0329c099 on his/next-v201. It sits directly on his/next d3da8b9e (its
  parent) and changes two files, his/15-stock-recovery.md and
  his/90-needs-hardware.md.
- Identity: noreply, as author and as committer.
- The branch also holds 2f447f76, the RE findings. They are byte-identical to the
  text cleared in review 48's diff check (cmp against
  `.work/clean-room/r48/v201-bootloader-findings-v2.md`), so they are not reviewed
  again.
- The diff is in `.work/clean-room/r49/his.diff`.

## What passes

- **No stock behaviour.** The change has no baud rate, handshake characters,
  framing, timings, vendor code addresses or encryption format. Review 48's Q2 list
  is kept.
- **The image extent:** 444 928 bytes for 0x08020000, VERIFIED (base plus file
  size). It fits sectors 1–4, as V1.0.1's did.
- **The unlock-key search:** HIGH, rests on disassembly, with the static-search
  limit stated.
- **The V2.0.1 documented path** through the Control application's SYS → BASEBAND
  UPDATE, VERIFIED from the public guide.
- **HIS 70's silent, idle CTRL link** is named as a recovery-path rule, with no
  timing as the reason.
- **HIS-19** gains the line's Main-side end. The proof stays F1, after the steps.

## Changes

| # | Where | Problem | Change |
| --- | --- | --- | --- |
| W1 | HIS 15 transport paragraph; HIS 90 HIS-19 status | "drives one more line **to the Main** first (HIGH on the Control side)". The Control-side code shows that the Control drives a line, an I/O-expander output and a GPIO, before the transfer. Where the line goes is not in the code, so "to the Main" is inferred and cannot be HIGH. If the line went elsewhere, the MUST NOT and HIS-19 would point at a pin that does not exist. | "drives one more line first (HIGH, Control side, **rests on disassembly**); that it reaches the Main, and where (NRST or a boot pin), is HYPOTHESIS (HIS-19)". Make the same change in the HIS-19 status cell. |
| W2 | HIS 15 V2.0.1 evidence line and documented-path line | The source is weaker than V1.0.1's. (a) The date "9 Dec 2026" does not match the pack name 261210001 or the findings' folder (2026-12-10); give the date from a named source, or the pack name only. (b) "from xiegu.eu" names no page. (c) The guide is said to be "in the same pack", but the findings list the guide PDF beside the pack. | Cite it as V1.0.1 is cited: the download page's URL (a page, not a deep file link), the pack file name with its full sha256, and the guide's file name, saying where it lies (in the zip or beside it) with its sha256. |
| N1 | HIS 15 "so candidate 1 is likely" | The tag is missing, and it sits under the heading "two candidates (HYPOTHESIS)". | "so candidate 1 is PROBABLE for V2.0.1 (the Control side HIGH, the Main side HYPOTHESIS)". |

## emu's points

- **The MUST NOT on a line not yet named:** it is fine as worded. It binds when
  HIS-19 names the pin, and until then there is nothing to implement. With W1
  applied it also holds if the line turns out not to reach the Main, because then
  HIS-19 names nothing. No interim rule is needed in HIS 15. Until then the product
  side drives only pins this HIS gives a function. If an interim rule is wanted, it
  belongs in a product decision, not here.
- **The source line for V2.0.1:** see W2. A page URL and the file names with sha256
  are enough. A deep URL is not needed.

## Verdict

**Not cleared as is.**

- W1 and W2 are needed.
- N1 should be applied.
- A diff check of the fix commit is enough.

## Diff check (emu's b038e740, same day)

b038e740 sits on 2f447f76 and 0329c099 on his/next-v201 and changes only HIS 15
and HIS 90. Identity: noreply, author and committer. The diff from 0329c099 is in
`.work/clean-room/r49/fix.diff`. Every changed line is W1, W2 or N1.

- **W1:** HIS 15 and the HIS-19 status cell now read "drives one more line first
  (HIGH, Control side, rests on disassembly); that this line reaches the Main, and
  where (NRST or a boot pin), is HYPOTHESIS".
- **N1:** "Candidate 1 is PROBABLE for V2.0.1 (Control side HIGH, Main side
  HYPOTHESIS)".
- **W2:**
  - The date now comes from the guide's title page ("December 2026"), and 9 Dec is
    gone.
  - The download page is named as https://xiegu.eu, the G7250 product page,
    Downloads tab. emu has no trusted fetch of the product page URL, so this is
    accepted.
  - The pack's file name is given, and the guide is named as lying inside the pack.
    The Pileup PDF beside the zip is not cited, which is correct.
- **The hash prefixes (emu's deviation): accepted.**
  - A 16-hex sha256 prefix (64 bits) is enough to identify a public file for
    traceability. It is not a secret.
  - The full values are in emu's message and in the RE findings' sources. If the
    coordinator wants them in a file, a sums file under
    `re/analysis/firmware/2026-12-10_Xiegu_G7250_V2.0.1/` (exempt) is the better of
    the two options, with HIS 15 pointing to it. An allow-list entry in his/ is not
    needed for this.
  - That choice is the coordinator's, not a gate condition.

**Diff check: CLEARED.** his/next-v201 at b038e740 (0329c099, 2f447f76, b038e740)
may go to his/next.
