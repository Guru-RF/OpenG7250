# HIS gate review 96: fw/v2-m3 444bdd92..dcdf63ab

Date: 2026-12-14. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The cleared m3 head is 444bdd92 (review 94), so there is no gap. The range is one commit,
dcdf63ab, with no merge, in 2 files (+56 -7). 444bdd92 is an ancestor of dcdf63ab. On origin,
fw/v2-m3 = dcdf63ab.

- net.rs address_change now:
  1. disarms first with DropReason::SessionChanged;
  2. flushes the waiting event push, so the TX_ARM_STATE, TX_ARM_TOKEN and TX_STATE push goes from
     the old address in one packet;
  3. ends the session;
  4. waits for RF gone, or at most t_reset_wait (the new rf_gone_wait).
- The basis is A1.6, A3.2, A3.9a items 1 and 1a, A1.11a and B9.4, all the product's own rules.
- A SET_CONFIG while armed works the same way when its first effect is DisarmForMaintenance or
  DisarmForAddressChange. It disarms, then runs the unkey to RF gone, at most t_reset_wait, before
  any store write (B2.3 "Flash work", 0055).
- The forbidden.rs pins follow: a new test for the SET_CONFIG order, and the address_change test
  rewritten.
- The ek23 figures are the product image's own on the emulator:
  - no drop push in T-A1-35;
  - the drop 0.135 ms after drive 0;
  - the bias at 0 and SEND released 1.328 s later.

## Checks

- Token scan (r67/scan.py): "the bias to 0 and releases SEND" and "the bias at 0", the product's
  unkey order (A3.9a). The bias and SEND are cleared HIS 85 terms, and no channel, pin or register
  value is named.
- "A sector erase stalls the processor" is a property of the MCU's flash (an access to a bank
  while it is being erased waits, ST RM0468). It is not a board or stock fact. The emulator run
  ek23 is the evidence the commit gives, and B2.3 already keeps flash work off while keyed. No HIS
  statement is needed.
- No pin, chip register, stock sequence, timing or value, EEPROM calibration or crystal value
  appears.

## Verdict

CLEARED, no findings. The cleared m3 head is now dcdf63ab. The dcdf63ab emu-keys image follows from
openg7250 and will be recorded in the next review. Review 94 N1 stays open for the next 0139 touch.
