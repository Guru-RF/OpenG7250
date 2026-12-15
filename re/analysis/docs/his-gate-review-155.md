# HIS gate review 155: fw/v2-m3 5b5af363..1c2f46b2

Requested by openg7250 (15 Dec). Base 5b5af363 is the cleared fw/v2-m4 and fw/v2-m1 head (reviews 149 and 150). The cleared m3 head before was 96080ad3, an ancestor.
Gap check: one commit, 1c2f46b2, parent 5b5af363, no merge. `git log 1c2f46b2 ^5b5af363 ^96080ad3 ^173e47f4` gives that one commit. 1c2f46b2 is origin/fw/v2-m3.

## Scope

safety keypath.rs:
- A break-in CWX edge whose board key sequence is still under way (key_wait == Cwx, fw's F2) is no longer marked refused (cwx_blocked), so the keyer gets the paddle bits. Elements and the hang delay then follow B10.5a and B10.5b.
- An edge that poll_key_wait gives up (released, refused, or failed on the board) sets cwx_blocked, so the keyer is blocked until both paddles are released (A3.9a item 3).
- New host test: a sequence over two passes gives one dot, the 200 ms hang delay and the unkey, and a dropped run blocks the keyer.

## Checks

1. Token scan over the commit: no hit. Only spec items (A3.9a item 3, B10.5a, B10.5b) and fw's own state names appear.
2. The reason given (emulator ek43 on 8f62d9e2-emu-keys: keyed like a straight key, no element, no hang) is an emulator observation of fw's own code, not stock behaviour.
3. Safety (0023, 0025): the key still goes on only through poll_key_wait and the board's key sequence. No step of the sequence is skipped. A given-up key now blocks the keyer as a refused edge does, the same strict rule as before, so a stuck paddle cannot re-key without a release. The hang delay is the host-set value under B10.5b. No safe state is relaxed.
4. Full line: g7250-fw-m3 .work/logs/rgate-lit-full1c2f46b2.log, a job at 1c2f46b2 ("rgate-job: og7250 at 1c2f46b2", "== revision 1c2f46b224"). It has 285 "test result: ok", 0 FAILED and "rgate: ended DONE code 0". The new test runs in it. This extended job (tests and builds) has no FULL-LINE-OK marker. openg7250 did not claim one, and it is not required for this check.

## Verdict

CLEARED, no findings. Cleared fw/v2-m3 head: 1c2f46b2. Images still to come. fw/v2-m1 may move to 1c2f46b2.
