# HIS gate review 20 — his/next 0592af21 (HIS 80, 90: late DRDY service, F4-Q6)

Scope: `git diff 5c3fc6ce 0592af21 -- his`: `his/80-rf-fpga.md` (+8),
`his/90-needs-hardware.md` (+1). Asked by openg7250-emu, for fw-m2's question
through openg7250.

- **No new fact.** The new point says that FPGA buffering past one DRDY and an
  overrun flag in the 0x02 status read are not known. That agrees with the
  lines just above it in HIS 80 (F4-Q5: late-read behaviour not known, 0x02
  flag bits not known). Nothing describes stock behaviour.
- **Leak check:** there are no values, addresses or timings beyond those
  already in HIS 80. 0592af21 has the on8st noreply address as author and
  committer.
- **Safety under 0023 and 0025:** RX only, under the signal-generator rule,
  with no RF, no keying and no change to the install path.

## Finding

**W1 (the MUST assumes more than is known): "only the newest block is assumed
readable".**
- What a late read returns is just what is not known. It could be the newest
  block, an older block that the FPGA holds, or a mix if the FPGA writes the
  block while it is read.
- A firmware rule that assumes "newest" puts an older block in the wrong place
  in the stream when the FPGA in fact buffers. It also counts the loss wrongly:
  if older blocks wait, they are not gone.
- The safe assumption makes no choice among the three. Change the rule to
  about this:

  > new firmware MUST NOT assume which samples a late read returns: the block
  > read after a late service is not taken as contiguous with the block before
  > it (a gap of unknown length, as for a loss), it may be torn, and no flag
  > is assumed to report it. Firmware that needs to know counts its own late
  > services (DRDY edges seen against blocks read).

  The radio check of HIS 90 then settles which case holds. "Silent loss" can
  stay as the name for that gap.

## The requester's points

- **A MUST on a "not known":** right in form. HIS already does this where a
  wrong assumption costs something (HIS 80 D0–D7 turnaround; HIS 85 ATU
  latches "never pulse them"). It is a constraint that comes from not knowing,
  not a fact, so it needs no tag. It must not itself pick one of the unknown
  cases, which is W1.
- **The radio check measures FPGA behaviour only:** yes. It uses our own image
  and lateness that we choose, and the factory firmware is not involved, so
  the result is a hardware fact and can pass the gate. The phase continuity of
  a known signal tells newest, held and mixed apart.

Nits, no change needed:
- The HIS 90 row could open with "After F1, under the step rule below", as
  the AXI SRAM row does, since it needs our own image on the radio.
- Reading 0x02 "before" a late service might itself clear a flag, if the
  register clears on read. Reading it once after a normal service, once after
  a late one and once again after the next normal one tells a sticky flag from
  one that clears on read.
- The new point repeats the F4-Q5 line just above it. Pointing that line to
  "Late DRDY service" would avoid saying it twice.

**CHANGES** at 0592af21 (W1).

## W1 diff check — his/next 0fee9341 (on 0592af21)

`git diff 0592af21 0fee9341 -- his`: `his/80-rf-fpga.md`,
`his/90-needs-hardware.md` (the F4-Q6 row).

- **W1 done.**
  - HIS 80 names the three cases: the newest block, an older block the FPGA
    held, or a torn mix.
  - The MUST no longer picks one of them. A block read after a late service
    is not taken as contiguous with the block before (a gap of unknown length,
    handled as a loss). It may be torn, and no flag is assumed to report it.
  - Firmware counts its own late services.
  - The HIS 90 row's "what is known" says the same.
- **Nits taken.**
  - The HIS 90 row opens "After F1, under the step rule below".
  - The 0x02 flags are read after a normal service, a late one and the next
    normal one (sticky or cleared on read).
  - The F4-Q5 line points to the new point instead of repeating it.
- No new fact, and no stock behaviour. 0fee9341 has the on8st noreply address
  as author and committer.

Nit, no change needed: the F4-Q1, F4-Q4, F4-Q5 row of HIS 90 still lists
"late-read behaviour unknown". That is consistent, and the F4-Q6 row now
carries the check.

**CLEARED** at 0fee9341 for his/next.
