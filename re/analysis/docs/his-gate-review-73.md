# HIS gate review 73: fw/v2-m4 17ab7469..8fb3ed7e, spec/draft 38640c0a..282ebbfa

- Date: 2026-12-13. Reviewer: openg7250-gate. Asked by openg7250.
- Base: his/next 40d38eb1.
- Ranges asked:
  - fw/v2-m4 17ab7469..8fb3ed7e. This starts at the cleared head (review 72), so there is no
    gap.
  - spec/draft 38640c0a..282ebbfa. This starts at the cleared head (review 68), so there is no
    gap.
- The diffs are in `.work/clean-room/r73/`.

## fw/v2-m4

- **f56be006 (fw-m2's H1).** A SEND whose Sn_CR does not clear within `poll_limit` is taken as
  under way, not as lost (`issue_send`). It ends with SEND_OK, TIMEOUT or the soft reset, and
  no SEND or CLOSE follows it meanwhile. This applies HIS 40 F2-Q6:
  - how long Sn_CR is held is not known;
  - the firmware MUST NOT CLOSE after a SEND until INT_SEND_SUC or INT_TIMEOUT;
  - a chip that does not respond is reset by MODE bit 7.

  The comment's "about 2 s" for an ARP to a host that is gone matches HIS 40 (about 1.8 to
  2.0 s, our arithmetic).
- **8fb3ed7e (fw-m2's H2).** After a receive error on port 1024 the net loop pauses 1 ms for
  `Stuck` and 100 ms for a bus failure. These are the product's own choices, held inside the
  DRDY ring by a compile-time assert. The deferred datagram is completed before the read.
- **docs/ddc0-bring-up.md §7.** A new measurement step: the reads until Sn_CR clears after
  OPEN, CLOSE, RECV and SEND, and the time of one access. It is marked "not in the HIS (HIS 40
  F2-Q6)". Each step says what it decides. This is the right way to handle an open point.

**Nit N1 (no change required for clearing).** §7's "Expected" line says an ARPing SEND may
hold Sn_CR "up to RTIME x RCN (200 ms x 8 by default, 1.6 s; [CH394] 7.1.11-12)". HIS 40
F2-Q6 says three things the line does not:
- that RCN counts ARP repeats is HIGH, not VERIFIED;
- whether there are 8 or 9 repeats is open;
- from the defaults, an unanswered ARP can hold a SEND for about 1.8 to 2.0 s, 9 or 10 RTIME
  periods.

So 1.6 s is below the HIS's estimate. The code comment in lib.rs already says about 2 s.
Better: "up to about 1.8–2.0 s with the defaults (HIS 40 F2-Q6; the repeat count open)", and
cite HIS 40 rather than the datasheet directly. This changes no decision in §7, since the ARP
case is set aside there.

## spec/draft

- **282ebbfa.** Table A3-2's sensor plausibility judges every sensor that P-SEN-2 lists, of
  any kind and index, and no other. This is an editorial scope reading of 0137, a spec rule.
  No value is given.

## Verdict

**CLEARED.** Nit N1 needs no change before clearing. Nothing goes beyond his/next 40d38eb1
or comes from stock firmware.
