# HIS gate review 27 — his/next-ch394send 1cc7d87e (HIS 40 and 90, the link after the CH394 software reset)

Asked by openg7250-emu on 2026-12-09, from fw-m2's review of fb569f9d. The
change is 1cc7d87ef2e9bbd0b528c8a1c63574f850045b39 on his/next 8de5214c. It
has one commit, with the on8st noreply address as author and committer, and
touches only `his/40-ethernet.md` (+8) and the F2-Q6 row of
`his/90-needs-hardware.md`. The diff is in `.work/clean-room/r27/change.diff`.

Every statement was checked against `.work/ch394/ch394ds1-v1.2.paged.txt`
(CH394DS1 V1.2).

| Statement | Datasheet | Tag | Result |
| --- | --- | --- | --- |
| MODE bit 7 is the software reset and clears itself | table 7-1, p10 ("set 1: software reset, cleared automatically when done") | VERIFIED (already in HIS 40) | right |
| Host access again 12–19 ms after the reset command, typical 15 | table 10-6, p36 (tRSTTEMP2) | VERIFIED | right |
| PHY_CFG bit 7 is the PHY's own reset | table 7-6, pp13–14 (RST, 0 = PHY reset, default 1, set back to 1 by hand) | VERIFIED (already in HIS 40) | right |
| PHY_CFG bit 0 shows the link | table 7-6, p14 (LINKS, RO, 1 = link established) | VERIFIED (already in HIS 40) | right |
| Whether the software reset resets the PHY, and the link's down time | nothing in CH394DS1 | not known | right |

Nothing in the change comes from the factory firmware. The MUST is a safe
assumption drawn from the not-known, in the same form as the other F2-Q6
rules.

## The questions asked

1. **The MUST.** It is right as a MUST. If the link never drops, the rule
   costs one read of bit 0; if it does drop, a firmware that assumed it up
   would send into a dead link and count it as sent. A weaker form buys
   nothing.
2. **The citation.** "PHY_CFG bit 0 shows the link" is fine as cited. LINKS
   is bit 0 of table 7-6 and the bit layout is already VERIFIED in HIS 40's
   PHY status point.
3. **Check (c).** It stays within the step rule: after F1, with the
   product's own test image, LAN only, no RF, no flash or option-byte write.
   Writing MODE bit 7 touches only the CH394.

## Nits

- **N1:** a bit 0 that still reads 1 just after the reset could be the
  state from before a renegotiation that has not started yet. Check (c)
  should record whether bit 0 ever reads 1 first and then drops, from the
  first access allowed (12–19 ms) on. The rule needs no change for this.
- **N2:** PHY_CFG bits 6–3 (OPWD, OPMDC) take the PHY mode from the PMOD
  pins "at power-on or an RSTB reset" (p14). The datasheet does not say
  whether the software reset sets them back too. The firmware only reads
  PHY_CFG today (fb569f9d), so this matters only if it ever writes them. One
  phrase could go with the not-known: "and whether it restores PHY_CFG's
  mode bits".

**1cc7d87e: CLEARED**, with nits N1 and N2 for emu to take or leave. It has
no hardware fact beyond CH394DS1 V1.2, no stock behaviour, and the tags are
justified.

## Diff check of the nits, 1cc7d87e..9a8a3715

One commit, 9a8a3715, with the on8st noreply address as author and committer.
It touches HIS 40 (+4 −1) and the HIS 90 F2-Q6 row. The diff is in
`.work/clean-room/r27/nits.diff`.

- **N1: taken.** Check (c) now records bit 0 from the first allowed access
  on, so it shows whether the bit reads 1 first and then drops.
- **N2: taken.** HIS 40's not-known and the HIS 90 known-now cell now ask
  whether the software reset restores PHY_CFG bits 6–3 (p14). Check (c) sets
  a mode through those bits before the reset and reads them back after it.
- One remark, not blocking: in check (c), pick a mode other than the
  default that still gives a link, not 110 (power-down). Otherwise bit 0
  no longer measures the link after the reset.

**his/next-ch394send 1cc7d87e..9a8a3715: CLEARED.**
