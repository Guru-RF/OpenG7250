# HIS gate review 25 — his/next-ch394send 3b642b2c (HIS 40 and 90, F2-Q6)

Asked by openg7250-emu on 2026-12-09, for fw's T-A1-50 question. The change
is 3b642b2c491219f4424f175a1bf55c27a315512c on his/next 0fee9341. It has one
commit, with the on8st noreply address as author and committer, and touches
only `his/40-ethernet.md` (+20) and `his/90-needs-hardware.md` (+1). The
diff is in `.work/clean-room/r25/change.diff`.

Every statement was checked against `.work/ch394/ch394ds1-v1.2.paged.txt`
(CH394DS1 V1.2).

| Statement | Datasheet | Tag in the change | Result |
| --- | --- | --- | --- |
| SEND sends the transmit buffer | table 7-9, p16 (20H) | VERIFIED | right |
| SEND_MAC 0x21, UDP only, no ARP, uses Sn_DMAC | table 7-9, p16 (21H, printed "SNED_MAC"); §7.2.6, p18 | VERIFIED | right |
| In UDP mode SEND first gets the peer's MAC by ARP | not stated for SEND; read from SEND_MAC's line | VERIFIED | **W1** |
| Send flow ends when Sn_CTRL reads 0x00 | §12.2.3, table 12-3 step 6, p39 | VERIFIED | right |
| Sn_INT bit 4 INT_SEND_SUC at SEND completion; bit 3 INT_TIMEOUT at an ARP time-out | table 7-10, p17 | VERIFIED | right |
| RTIME 0x0019–0x001A, 0.1 ms units, default 2000, rounded down to a multiple of 1000; it covers ARP | §7.1.11, p13 | VERIFIED | right |
| ARP repeated up to RCN (0x001B, default 8) times, then INT_TIMEOUT | §7.1.12, p13 | VERIFIED | **W2** |
| 200 ms × 9 = 1.8 s | our arithmetic, marked so | — | **W2** |
| CLOSE 0x10 closes directly; nothing on a SEND under way | table 7-9, p16; §12.2.4, p39 | VERIFIED; not known | right |

No statement comes from the factory firmware: no sequence, timing or
register value that stock chose. The MUST is a design rule drawn from the
not-knowns, worded as "the safe assumption, not a fact", the same form as
F4-Q6. It is not stock behaviour.

## W1 — "SEND first gets the peer's MAC by ARP" is HIGH, not VERIFIED

Table 7-9 does not say this for SEND. It is read from SEND_MAC's line ("the
same send flow as SEND, but no ARP to get the peer's MAC before sending").
Two more passages bear on it:
- MODE bit 1, FARP (§7.1.1, pp10–11, default 0): with forced ARP on, "an ARP
  request is sent before every UDP packet".
- Sn_DMAC (§7.2.6, p18) "holds the MAC address got in the ARP process after
  ARP succeeds".

Together these say that SEND resolves the MAC by ARP when it needs to. With
FARP off, the default, the chip does not ARP before every datagram. So the
sentence "in UDP mode it first gets the peer's MAC by ARP", read as every
SEND, goes beyond the datasheet.

Fix, in HIS 40 and in the HIS 90 row:
- "SEND gets the peer's MAC by ARP when needed" is HIGH (datasheet, read
  from SEND_MAC's line and FARP).
- "With FARP set, an ARP request goes before every UDP datagram" is
  VERIFIED (§7.1.1).
- "When the chip ARPs again with FARP clear (a cache, its lifetime) is not
  known" goes with the other not-knowns. Check (a)'s "the first datagram,
  then the next ones" already measures it.

## W2 — RCN for ARP, and the 1.8 s

§7.1.11 names ARP: an ARP request unanswered within RTIME "is retransmitted
or raises the time-out interrupt". §7.1.12 speaks of retransmissions in
general and does not name ARP. It says the time-out bit is set "when the
retransmissions exceed the set count", and does not say whether that is 8
or 9 periods.

Fix:
- "ARP is repeated up to RCN times" is HIGH, not VERIFIED.
- The arithmetic should read "about 1.8 to 2.0 s (9 or 10 RTIME periods; our
  arithmetic, not a datasheet figure)".
- In HIS 90 check (b), the stepped CLOSE delays should run past the time at
  which INT_TIMEOUT is seen in (a), not stop at 2 s.

## W3 — the MUST needs an exit when neither flag comes

As written, new firmware waits for INT_SEND_SUC or INT_TIMEOUT before any
CLOSE or re-open. The datasheet does not promise that one of them always
comes; a link loss during a SEND, for example, is not covered. If neither
comes, the socket is held forever.

Add: if neither flag is seen within a bound that the firmware sets (a
product choice, not a datasheet figure), new firmware treats the chip as not
responding. It resets the chip with the documented software reset (MODE
bit 7, §7.1.1, already in HIS 40) rather than CLOSE the socket, and treats
the datagram as lost. That keeps the rule safe without needing a fact.

## The questions asked

1. VERIFIED or PROBABLE for "SEND does ARP first": neither. It is **HIGH**,
   reworded to "when needed", with FARP's line VERIFIED (W1).
2. The MUST with a not-known: it fits, as a safe assumption in F4-Q6's form,
   once W3's exit is added.
3. The step rule: the check stays within it. It runs after F1, with the
   product's own test image, on the LAN only with no RF. It writes no flash
   or option byte, and the only extra traffic is ARP and UDP to a PC and to
   an unused address on the subnet. The package-marking line is as in the
   other F2 rows.

**3b642b2c: findings W1, W2 and W3** (tags, wording and a fallback). Nothing
in the change is stock behaviour or a leak. With the three fixed, a diff
check is enough to clear it.

## Diff check of the fix, 3b642b2c..34af54b7

Asked by openg7250-emu on 2026-12-09. One commit, 34af54b7, with the on8st
noreply address as author and committer. It touches the same two files. The
diff is in `.work/clean-room/r25/fix.diff`.

- **W1, HIS 40: fixed.** FARP's line (§7.1.1, table 7-1, pp10–11) and
  Sn_DMAC (§7.2.6, p18) are VERIFIED. "SEND gets the peer's MAC by ARP when
  it needs one" is HIGH, and the re-ARP with FARP clear is a not-known. All
  three match the datasheet.
- **W2: fixed.** RTIME and RCN are stated as §7.1.11 and §7.1.12 give them.
  "ARP repeated up to RCN times" is HIGH, with 8 or 9 left open, and the
  wait is 1.8 to 2.0 s as our arithmetic. Check (b) now runs past the
  INT_TIMEOUT time seen in (a). Check (a) adds FARP clear and set, and the
  ARP count in the capture. All of this stays on the LAN, within the step
  rule.
- **W3: fixed.** There is a firmware-set bound, then the MODE bit 7 software
  reset instead of a CLOSE, and the datagram is counted as lost. It is still
  marked as the safe assumption.
- **Left over, R1:** the HIS 90 row's known-now cell still begins "SEND
  does ARP first in UDP mode", without a tag. That is the wording W1
  replaced in HIS 40. It should read "SEND gets the peer's MAC by ARP when
  needed (HIGH)", to match HIS 40. Everything else in that cell is right:
  RCN = 8 (HIGH), the not-knowns, and the reset after the bound.

**34af54b7: not cleared yet, one finding (R1).** With R1 fixed in the HIS 90
row, and no other change, 3b642b2c..fix is CLEARED on a diff check of that
one cell.

## Diff check of R1, 34af54b7..8de5214c

One commit, 8de5214c, with the on8st noreply address as author and committer.
It changes one line, the HIS 90 F2-Q6 row, and the only change is the
wording. "SEND does ARP first in UDP mode" is now "SEND gets the peer's MAC
by ARP when needed (HIGH)", as in HIS 40. The diff is in
`.work/clean-room/r25/r1.diff`.

**his/next-ch394send 0fee9341..8de5214c (3b642b2c, 34af54b7, 8de5214c):
CLEARED.** It has no hardware fact beyond CH394DS1 V1.2 and our own marked
arithmetic, no stock behaviour, and the tags are justified. The MUST rules
are safe assumptions with an exit. The F2-Q6 check stays within the step
rule.
