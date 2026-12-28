# HIS gate review 523: fw/v2-m4 f43176d2..987f7d80 (the CW fault, item 7, and T-A3-76's lag, item 2)

Verdict: **CLEARED**, both commits, no findings.
Cleared fw/v2-m4 head: 987f7d80.

## Range
- f43176d2 (cleared in 520) is an ancestor of origin/fw/v2-m4 987f7d80. Two commits (25000c39, 987f7d80), no merges.
- Author and committer are on8st <258096273+on8st@users.noreply.github.com> on both.
- Four files changed (+165 -42).
- Saved in .work/clean-room/r523/.

## Full lines
Each commit's own log shows 325 ok with none failing, 12 ==RUN== and 12 CLIPPY-OK, no FAILED, its own ==COMMIT==, and DONE code 0.

Flash A and B are 224812 on both, a saving of 128 bytes.

## Scans
- Diff token scan: no hits. Message scan: "TIM7", the keyer timer, our own choice.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: layout pins replaced by stricter ones, and two keypath assertions now asserting the whole 60 ms dot.

## 25000c39, item 7 (CWX's "RF commanded")
- **At a keyer-fed key,** the keyer runs in the pass that keys (`if self.keyer_feeds() { self.run_keyer(now, rf) }` in the key path). So the mark, and with it "commanded", start before any forward sample, and `t_blank` runs from the key, as for PTT. That removes the spurious RF_NOT_KEYED of T-A3-11.
- **After an element,** `t_blank` counts from its RF off at the keyer timer's edge: `cw.last_mark_end_us()`, rounded up to whole ms and never later than now. Before, it counted from the next tick, which could add up to about 2 ms per gap to RF_NOT_KEYED's detection time, the masking side I raised.
  - Rounding up to the key path's ms leaves under 1 ms. That is the clock's granularity, and it is stated in the test for every tick phase and period.
- **Tests:**
  - a CWX key at the settle's end with forward power at the first sample gives no fault, and the mark is on in that pass;
  - forward power at `t_blank` + 1 ms past the timer's edge faults, and at − 1 ms does not, for every tick phase and period;
  - the earlier stale-copy test now asserts the whole 60 ms dot, since the keyer starts in the keying pass.

## 987f7d80, item 2 (T-A3-76's lag) and the DDC0 cost
- **The lag's cause:** `safety_tick_us` was set at the end of `tick_limits`, about 0.5 ms after `tick_key`'s RF-gone poll. An RF-gone time that fell in between counted as judged, so no wake was set and the task slept to the next status packet (emu's idle case, 2.24 to 2.27 ms).
- **Now `tick_key` takes `safety_tick_us`** right after its down-link end, before the key path's tick polls RF gone.
- **A3.6's backstop stamp** (`crate::backstop::stamp_tick()`) is still taken at every `tick_limits`' end (p2.rs line 1272). Only the safety tick's own time moved, so "Stall while keyed" (0147 (b)) is unchanged.
- **The DDC0 regression** (T-B10-56 and -57 at 19.2 % against 0149's 18 % on f43176d2): the tick points are back to a check's start plus after each 1029 datagram (`check_ticked`), not every 1027 check. The past-RF-gone wake stays.
- RF gone and the relay command stay in the net task, with one SPI owner.

## For keying
987f7d80's set is the next candidate, on 510's list plus item 7:
- **item 2:** T-A3-76's lag at most `t_step` on the emulator;
- **item 7:** T-A3-11's break-in CW case passes, and RF_NOT_KEYED's blanking follows the element's RF off;
- **T-B10-56 and -57** back under 18 %.

## Clean-room
Our own firmware. No stock behaviour.
