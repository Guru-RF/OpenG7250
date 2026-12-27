# HIS gate review 448: tb/v1.1 19989bd9..15f38fde (with 446)

Verdict: **CLEARED**, no findings. 446 F1 is closed. With 448, the range eb91dab3..15f38fde (446 and 448) clears whole.
Cleared tb/v1.1 head: 15f38fde.

## Range
- 19989bd9 is an ancestor of origin/tb/v1.1 15f38fde. Two commits (3d1ff92e, 15f38fde), no merges.
- Author and committer are on8st <258096273+on8st@users.noreply.github.com> on both.
- Five files changed (+128 -12).
- Saved in .work/clean-room/r448/.
- **Units:** I ran the full discover on a detached checkout of 15f38fde, since removed: 2006 tests OK, as reported.

## Scans
- Diff token scan: no hits. Message scan: "adc" (a word fragment).
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## 446 F1, closed (15f38fde)
In `lag_step_check`:
1. **Pairing.** Each RF off is paired with the first relay command after it (rf.log tr, relay or relay_word), before the next RF off or the next key (rf 1 or key 1), with no time cap. A late command now fails: the unit case with a command 250 ms late reports "latest 250.00 ms" and fails.
2. **Counts.** The detail names "J of M unkeys judged", with the count that had no relay command before the next RF off or key. The unit case reads "1 of 2 unkeys judged (1 with no relay command ...".
3. **Nothing paired.** When judged with unkeys but none paired, it records a part ("0 of M unkeys ...") and sets `ctx.no_pass`, so the row is a skip, never a pass. There is a unit case for that.
- On the model the line stays information: T-A3-76 U and S are 1001 of 1001 judged, with 2.37 and 2.90 ms on its wall-clock ticks.
- **Accepted:** unkeys with no relay command before the next event are counted apart, not failed. A retune that keeps the TX state needs no relay move, and a key that came with no relay command it needed is caught by T-A3-76's TX-state and window checks.

## 3d1ff92e
- T-A3-13 sets agent_timeout_s to 25 for its fixture calls on the emulator only (emu's 147fde7f, cleared in 444). The bench waits at least 30 s on the socket.
- It is named in the row's notes and cleared before each test (core.py pops it), so no other row and never the model.
- This is a harness timeout for the flood's slow emulator. It changes no judgement. 3 unit tests.

## 446 and 448 whole
0153 (a) in tb:
- the spec import (a3714140);
- T-A3-76's hold and windows from the later of edge and unkey, and the `t_step` duty judged at every pairable unkey on the emulator;
- T-B10-32's floor with `t_step`.

With the 0153 set's runs at this head, a T-A3-76 pass on the emulator now shows the duty.

## Clean-room
Judging code. No stock behaviour.
