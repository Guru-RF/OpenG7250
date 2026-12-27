# HIS gate review 453: T-B10-51 (2) placed as a firmware fault; every image to date never keys

Verdict: **an image fault.**
- **0cec9687 and ad40e16e never key a radio,** joining 660a2a4e and every image before 306f8e5d. So **every image built so far never keys.**
- 440's clearance (suspended in 452) is **withdrawn**.
- The ad40e16e set (449) stays cleared for the emulator only. Its runs remain evidence for what the fix does not touch.
- A keying set can only come from fw-m4's fix, as a new set, with the j5 list plus T-B10-51.

## The placement (fw-m4, from the code, relayed by openg7250 on 2026-12-27)
- **From 13777f6f ("a key through the relays settles once")** there is no separate item-3 wait when relays must move on the emulator keying build.
  - `Relays::edge` keys at once, and the band relays' `t_settle` runs as the key sequence's Settle step.
  - The same packet latches the press as the first element (keypath.rs `!ok && iambic && key_wait == Some(Cwx)`, spec 6775dca2's rule for a press inside item 4's sequence).
  - The release 5 ms later ends nothing (`still` = `cwx_request() || first_press`). So the sequence runs to RF on (20943607) and the keyer sends the latched dot whole (20945974 to 21005974).
- **Up to 660a2a4e** the edge waited in item 3's relay wait, and a release there formed nothing.
- **Against the spec:** T-B10-51 and B10.5a: "the same dot with a DUC0 change that needs another RF-path state, released before the bounded wait of A3.9a item 3 ends, forms no element and no RF, and nothing is latched", with A3.1a (no latched edge).
  - The image transmitted a dot the operator had released.
  - It is the dummy-load bench's power, but a key nobody holds is the class of fault the keying stop exists for.

## The gate's own miss
I cleared 13777f6f in review 394 (fw/v2-m4 19d23008..cd323efe). I judged its one-settle change against T-A3-76's timing and the hot switch. I did not follow it into keypath's first-element latch, and so did not see that merging item 3's wait into item 4's Settle step also removed "a release in the wait forms nothing".

Lesson: a change that merges or removes a wait is checked against every rule that names that wait. Here that is B10.5a's first-element rules and A3.1a.

## On the proposed fix (keypath only)
Latch the first element only when the edge needed no relay move. With a move, the Settle step plays item 3's wait for that edge:
- a release before Settle ends gives the key up (no RF, `cwx_blocked`, nothing latched);
- held past Settle, latch then for the rest (SEND, RF delay, RF).
- T-A3-76's one settle is kept.

This matches the rows. With one settle, item 3's wait for such an edge ends when the Settle step ends, so "released before the bounded wait ends" is "released before Settle ends". After that the press is inside item 4's sequence, where 6775dca2's whole-first-element rule applies.

**What I want with the fix:**
1. **Host tests, iambic CWX with a relay move:**
   - released before Settle ends, including 1 µs before: no RF, no element, nothing latched, the next press a fresh edge;
   - held past Settle: the element sent whole;
   - the release exactly at Settle's end: the side named and tested;
   - a second press during the same Settle after a release: treated by A3.1a's edge rule, never as a latched first.
2. **The unchanged cases still hold:**
   - with no relay move, a dot shorter than item 4's sequence is sent whole (T-B10-51's first case);
   - with iambic clear, a press released before RF is enabled gives no RF.
3. **PTT with a relay move**, released during Settle: no RF. This is the same 'still' path, shown by a host test.
4. **A search in keypath** for any other latch taken at the edge while a relay move is pending (CWX, PTT, the keyer's paddles), with the result named.
5. **Its own full line,** then the gate review.
6. **A new set,** and on it the j5 list plus T-B10-51.
   - T-B10-51 failing on 0cec9687 or ad40e16e and passing on the fix set shows the row catches it.
   - The key-path items of the j5 list do not carry over from ad40e16e, since the fix changes keypath.

## Clean-room
Our own firmware. No stock behaviour.
