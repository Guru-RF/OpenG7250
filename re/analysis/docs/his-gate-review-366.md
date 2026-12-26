# HIS gate review 366: fw/v2-m4 f3857a77..371fe598

Verdict: **CLEARED**, no findings. The flash saving promised in review 358 is delivered.
Cleared fw/v2-m4 head: 371fe598.

## Range
- f3857a77 (cleared in 358) is an ancestor of origin/fw/v2-m4 371fe598. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Ten files changed (+66 -22).
- Saved in .work/clean-room/r366/.
- **Full line** (rgate-test-371fe598.log):
  - 325 "test result: ok", none with failures;
  - FULL-LINE-OK 2;
  - eleven ==RUN== and eleven CLIPPY-OK;
  - no FAILED;
  - ==COMMIT== 371fe598;
  - "rgate: ended DONE code 0".
- **Flash:** A 224684, B 224716.
  - That is 864 under f3857a77 (225548 and 225580).
  - It is also 384 under ef9bbf45 (225068 and 225100), so the +480 of review 358 is repaid, as openg7250 promised when waiving the rule.

## Scans
- Diff token scan: no hits. Message scan: the crate name ch394 and the type Ch394 only.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: one, replaced. load_line's layout pin now ends with `write_bytes(&line.b[..line.n])` in place of `line.as_bytes()`. It pins the same structure.

## Content
- **#[inline(never)] on eight functions,** which changes code placement and nothing else:
  - net::step_us;
  - TakeGate::may_take;
  - Limits::trip;
  - HpOrder::edge;
  - Store::read_header;
  - proto dhcp::base;
  - Ch394::rx_pending;
  - calset's highest-law search, moved word for word into highest_law and called twice as before.
- **Server::effect** replaces 13 copies of `let _ = self.effects.push(e)` with a single call that does exactly that. A full queue still drops the effect, as each place did.
- **LineBuf** replaces heapless::String in load_line. Each write_str appends only if the whole text fits, and otherwise returns an error with nothing appended. That is heapless::String's push_str semantics, so the bytes are the same, and the longest line still fits LOAD_LINE_MAX (the host test from 358).
- **Timing.** The safety paths affected (Limits::trip, HpOrder::edge) gain one call each. That is a few cycles, against bounds in milliseconds. The tick's work and its order are unchanged.
- **No behaviour change.** The full line, with all 325 test groups unchanged, supports that.
- **Clean-room.** Code placement in our own firmware. No hardware fact, no stock behaviour.
