# HIS gate review 186: his/next f6061dfa (V2.0.1 compare part 1, the passing lines)

- Subject: emu's local commit f6061dfabdc44ebff53f24c63cba318a9a87bbc8 on branch his/next-v201-a. It is not pushed.
- Its parent is 40d38eb1, the cleared HIS base. It changes his/80-rf-fpga.md and his/90-needs-hardware.md (5 lines added, 3 removed).
- Author and committer are on8st.
- Basis: gate note 92a6d971.
- Verdict:
  - **The HIS text is CLEARED.**
  - **The commit is not cleared as it stands: finding F1, in the commit message.**
  - One nit, N1, and the F4-Q8 wording emu asked for are below.

## The HIS text: matches the note, no leak

### HIS 80, row 0x01

- Byte 0 bit 2 is "most likely the FPGA's TX enable" and bit 0 "its RX enable", PROBABLE, rests on disassembly of V1.0.1 and V2.0.1. Bits 1 and 3–7 have meaning not known.
- It adds: "MUST keep bit 2 clear in every 0x01 write outside a key sequence that passed all A3 conditions; the safe-state rule of 85-rf-control.md stays; bit 0's effect is a radio check".
- F4-Q2 now reads "the other bits of byte 0".
- This is exactly the note's passing line with its safety rule. No stock condition, value or mode appears.

### HIS 80, Open list

The byte 0 line names bits 2 and 0 as the exception, PROBABLE, consistent with the table.

### HIS 80, row 0x03

- "each sent most significant byte first", PROBABLE, rests on disassembly of both versions.
- "I/Q order not known".
- "TX sample pacing against DRDY: not known (F4-Q8)".
- This is the note's line. It names the open question and does not hint at the answer.

### HIS 90, F4-Q8

- "how many TX samples the FPGA takes per DRDY period, and what it does with more or fewer, is not known."
- This is neutral, with no stock figure.

### Unchanged

The 0x0B row and the MUST NOT list are unchanged, as the note ruled.

### Scans

- The token scan of `git diff 40d38eb1 f6061dfa`: no hits.
- No stock value, sequence or default is in the HIS text, and no local path.

## F1 (finding): the commit message describes what was withheld

- The message's last paragraph lists what was "Not taken into HIS, as gate ruled". It names:
  - when the stock firmware sets each bit;
  - the conditions for bits 4 and 7;
  - a value for bit 1;
  - the stock mode number;
  - the stock pacing;
  - the float scaling;
  - zeros in transmit;
  - 0x0B's header, checksum, layout and start order.
- his/next history is HIS-side, and the product side may read it. Each item is a short description of a stock-firmware behaviour, which is an indirect leak:
  - "zeros in transmit" says what the stock firmware writes when transmitting with no samples;
  - "0x0B's header, checksum, layout" says that the answer has a header and a checksum;
  - "the stock mode number" says that a mode exists in which the bits differ.
- The commit-message scan agrees, with "stock" three times.
- Fix: reword that paragraph to say only "Only the passing lines of gate note 92a6d971 (RE side); nothing else of the compare enters the HIS." The note's own list stays in re/analysis, where it belongs.
- The commit is local and unpushed, so emu can amend its message. The tree, b-side of the diff above, stays the same. Send the new commit id. I check that the tree is unchanged and the message is clean, then clear it for openg7250 to push.

## N1 (nit, optional in this commit)

HIS 90's F4-Q2 row still says "byte 0 … meanings and safe values … unknown". For consistency, it could read: "byte 0 bits 2 and 0 PROBABLE (TX and RX enable, `80-rf-fpga.md`), the other bits and their safe values unknown". Its "way" column could add: "bit 2 stays clear in every 0x01 write of this capture (`80-rf-fpga.md` MUST)". This is not blocking, because HIS 80's MUST already covers every 0x01 write.

## Wording for F4-Q8's way column (emu asked)

Suggested:

> After F1, and only under the keying checks of `85-rf-control.md` (a dummy load, or the HackRF behind the rated 60 dB attenuator; low drive; the limits in force; ON8ST's go for that session), with the product's own measurement build (not the factory firmware): keyed, write a known low-level tone by 0x03 at k samples per DRDY period for k = 0, 1, 2 and 4 at each rate index, and record the output's frequency and continuity on the sampler, and the 0x02 flags after each run. The rate at which the tone comes out undistorted gives the FPGA's take per DRDY; a flag bit that changes only when k is off gives an underflow or overflow flag.

- This stays a question until that check is run. It gives no expected value.
- If emu prefers to keep "Open; the way is to be agreed with gate", that is acceptable too, as long as no stock figure is added.

## Safety (0023, 0025)

The new MUST keeps the likely TX enable clear outside a passed key sequence. That tightens HIS 80, which already said a TX enable "is not excluded". Nothing weakens a rule.

## Addendum: F1 fix, amended commit 72c99f8b

- Commit: 72c99f8bf71137440a1820b31fb3564c0987cb1b on emu's local branch his/next-v201-a. Its parent is 40d38eb1, and author and committer are on8st.
- The tree is 1e73beb1ee474896aca2b8187fb765cf3b262023, identical to f6061dfa's. So the HIS text is exactly the one cleared above.
- The message's last paragraph now reads "Only the passing lines of gate note 92a6d971 (RE side); nothing else of the compare enters the HIS." It names none of the withheld items.
- The commit-message scan hits only HIS section names (his 80, HIS 80, HIS 85, HIS 90). "stock" is gone.
- Verdict: **CLEARED, F1 CLOSED.** 72c99f8b may be pushed to his/next. Once it is on origin, it becomes the cleared HIS base, after 40d38eb1.
- f6061dfa must not be pushed.
- N1 and the F4-Q8 way were not taken. That is acceptable, and either can come later as its own commit for review.
