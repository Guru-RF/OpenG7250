# HIS gate review 184

- Ranges:
  - fw/v2-m4 3683aa56..0afdf283 (one commit, docs only);
  - tb/v1.1 48b18d20..2862d55b (one commit).
- Neither range has merges, and each base is an ancestor of its head.
- Cleared HIS base: his/next 40d38eb1.
- Verdict: **CLEARED, no findings.** Cleared heads: fw/v2-m4 0afdf283 and tb/v1.1 2862d55b.

## fw/v2-m4 0afdf283: docs/tx-lock-audit.md

- The state line now says the audit of afaac685 was re-checked unchanged on 3683aa56, and gives the reason. Since afaac685 the key path runs from more places in the same net task, and the read path and the clock reads changed. But no permit, fact, hook caller, write, order or bound changed, and the named tests still pass.
- Section 7's DUC row now names `P2::duc_iq_cpu` beside `P2::duc_iq`, because duc_iq_cpu has held the check since e69e873d.
- I read `duc_iq_cpu` at 0afdf283. It computes `iq_tx_ok` from record tx bit 1, tx bit 4 and the measurement flag (B10.7, 0124 (a)). It discards I&Q that is not the owner's or not taken, before the FIFO, and counts the reason (`duc_not_tx`). So the row is right.
- The named test, `the_measurement_flag_counts_as_tx_bit_4_for_duc_iq_and_nothing_else_does_0124`, is unchanged.
- This is docs only, with no code change, so no new full line is needed. The code at 3683aa56 is the same, and review 182 cleared it with 285 ok.

## tb/v1.1 2862d55b: T-A3-81 (b) and (c)

The readings are now set and cleared per trial. Emu run a381e on e69e873d showed the reverse reading still above S2 at each new key, so the radio tripped the SWR limit at once and the key was not confirmed. This was a bench fault, not an image fault. Now:

- the readings are cleared before each case;
- the key is made with no reverse power;
- forward and then reverse power are injected only after the key is confirmed, at the random phase;
- both are cleared (value 0, without while_keyed) after TX_STATE and LIMIT_STATUS are read, before the next key.

Units are included. This is bench code only, and sensor.set is the cleared emu interface.

## Scans

- The fw docs diff: no token hits.
- The tb diff gives 4 lines: TX_STATE 0x02040000 (reason 4 with limit id, as read) in a docstring and in the units, and "the image does not latch the limit", a fact about our image.
- The commit-message scan hits 0x02040000 and "latch", the same.
- No stock-firmware content and no local paths.

## Safety (0023, 0025)

- The audit's statement is accurate for 0afdf283.
- The tb change makes the SWR trial key cleanly before it injects, so (b) and (c) now test the limit's reaction under a stream, as A3.10 asks.
- No limit or keying code changes.
