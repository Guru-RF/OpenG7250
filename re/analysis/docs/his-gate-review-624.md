# HIS gate review 624: his/next ca9bb856..70f4937b (local, branch his/next-ch394-f2q7)

Range: one commit on the local branch his/next-ch394-f2q7, in emu's
worktree, on top of origin his/next ca9bb856. It answers 623 N3. It is
not pushed; emu pushes it to his/next after this clear.

Verdict: **CLEARED, no findings.** It also carries one correction of my
own.

## What changed

- `his/40-ethernet.md`: a bullet "Interrupt and receive-buffer behaviour
  (F2-Q7 to F2-Q10)" with four questions for CH394DS1:
  - F2-Q7: is Sn_INT held until the host clears it?
  - F2-Q8: is INT# a level while any enabled bit is set, with no new
    fall while it is low?
  - F2-Q9: in UDP mode, is RX space freed at RECV, not at the Sn_RX_RD
    write?
  - F2-Q10: in UDP mode, is unicast taken only for SIPR, broadcasts
    apart?

  Each is stated as **not answered**, and the emulator's model as
  PROBABLE on W5500 compatibility, "an analogy and not a CH394 fact".
- `his/90-needs-hardware.md`: four rows, each with its state, the
  CH394DS1 section to read, and a radio check.

## Checks made here

- Range: ancestor ok, 0 merges, author and committer on8st, 0 stock
  words. The message hits (HIS 40, CH394, Sn_) are HIS names in their
  own file.
- **No answer is given from memory and no section is cited.** That is
  right for four unread datasheet points. Nothing is tagged above
  PROBABLE.
- **The tag's basis is stated correctly.** HIS 40 on his/next (changed
  since my gate worktree's copy) says CH394DS1 never names the W5500, and
  that the register map's match to the W5500's is our own comparison of
  the two published maps. The new bullet's "the register map is the
  W5500's, as above" points to that comparison. PROBABLE on a register
  map we compared ourselves, for behaviour the map does not show, is the
  highest tag it can carry, and the bullet says it is an analogy.
- **The radio checks are product-image, LAN-only checks** (Sn_INT read
  again, PC13 on a scope, Sn_RX_RSR between the write and RECV, a unicast
  to another address). None keys, and none uses the factory firmware.
- **No stock behaviour** is stated.

## Correction of my own

In my answer of 2 Jan on emu's RX-at-RECV fix (the reply that went with
review 620), I wrote that HIS 40 says the CH394 is W5500-register-
compatible "per its datasheet (HIGH)". That is wrong for his/next: the
compatibility is our comparison, not the datasheet's. I read an older
copy of HIS 40 in my worktree.

The conclusion stands, with the basis corrected. The RX-at-RECV fix and
the SIPR filter stay PROBABLE on our register-map comparison, named as an
analogy, with the A/B. F2-Q7 to F2-Q10 now record them as open.

## Notes (no finding)

N1. F2-Q8 names GINT/GINTE, SINT/SINTE and Sn_INT/Sn_INTE.
- GINT, GINTE and Sn_INT are already in HIS 40.
- SINT, SINTE and Sn_INTE are new here.

When CH394DS1 is read, take the register names from it and correct them
in the question if they differ.

N2. I now read HIS from origin his/next, not from my worktree's his/,
when I cite it.

Cleared: 70f4937b, for push to his/next.
