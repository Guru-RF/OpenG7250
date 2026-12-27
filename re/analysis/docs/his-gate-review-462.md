# HIS gate review 462: fw/v2-m4 ad40e16e..08e38ede (the T-B10-51 (2) fix)

Verdict: **CLEARED**, no findings.
Cleared fw/v2-m4 head: 08e38ede.

## Range
- ad40e16e (cleared in 447) is an ancestor of origin/fw/v2-m4 08e38ede. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+186 -5): crates/safety/src/keypath.rs and crates/safety/src/relays.rs.
- Saved in .work/clean-room/r462/.

## Full line
Its own log shows 325 ok with none failing, 12 ==RUN== and 12 CLIPPY-OK, FULL-LINE-OK, no FAILED, `==COMMIT== 08e38ede`, and DONE code 0.

Flash A is 225036 and B 225068, under ef9bbf45.

## Scans
- Diff token scan: no hits. Message scan: "latch", our own term.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none. 22 are added.

## Product code
- **`Relays::in_place(need, now)`** is true only when nothing is pending and the relays are in `need` and settled.
- **`KeyPath::key_or_wait`** sets `settle_is_wait` = `rf.key_settles() && !in_place(...)`, fresh at every edge.
  - So an edge whose relays must move, on a build whose key sequence settles them (the emulator keying build, one settle since 13777f6f), treats that settle as A3.9a item 3's wait.
  - Relays that are in place but not yet settled count as moving, which is the safe side.
  - On other builds it stays false, and behaviour is as before.
- **`latch_first_press(s, settle_ended)`**, one out-of-line body for its three callers, latches an iambic CWX press as the first element only when `settle_ended || !settle_is_wait`.
  - At the edge and in `key_through_relays`, it is called with `settle_ended` false. So with a relay move, nothing is latched there.
  - With nothing latched, a release leaves `still` (`cwx_request() || first_press`) false, and the key is given up: no RF, `cwx_blocked`, nothing latched. That is T-B10-51 (2) and B10.5a as 9308a1ad states it.
- **`poll_key_wait`**, at the pass where the key goes on (`keyed && settle_is_wait`), latches the press then. So a press still held when the settle ends is the first element, sent whole (B10.5a item 4, 6775dca2).
- **A given-up CWX edge** keeps blocking the keyer until a packet with both paddles at 0. Unchanged, and A3.1a's edge rule.
- **PTT** judges `req.ptt` live, and was never latched.

## Host tests, against 453's list
1. Iambic CWX with a relay move:
   - released 5 ms in, or before the settle's end (the "1 µs before" as a release acted on before the pass that finds the settle ended, the finest the key path's pass allows): no RF, no element, nothing latched; the next press after a 0 packet is a fresh edge with its own dot;
   - held past the settle: one whole 60 ms dot, then the unkey after the 500 ms hang with reason Released;
   - released exactly at the settle's end: the side named;
   - a second press in the same settle: at 8 ms not an edge (B11.6a), and at 16 ms after a 0, its own sequence.
2. Unchanged: with no move, a dot released 5 ms in is sent whole; with iambic clear, a release before RF on gives no RF.
3. PTT with a band change, released 5 ms into the settle: no RF; held: keyed.
4. The keypath search: the only edge latch is the CWX first press. PTT judges `req.ptt` live, the paddles act only once keyed, and the ATU's `still` is a command by design.

All six of 453's points are answered. The bench side is in tb ce7c0f6d (459 to 461).

## Clean-room
Our own firmware. No stock behaviour.
