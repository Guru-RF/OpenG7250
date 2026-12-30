# HIS gate review 568: tb/v1.1 b981160f..4112682b (T-A3-82 (f): the duty's end and the SWR trip, from emu's f82g)

Verdict: **CLEARED**, no findings, one note. Cleared tb/v1.1 head: 4112682b.

## Range
- b981160f is an ancestor of origin/tb/v1.1 4112682b. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+215 -19): t_a3_82.py, t_a3_83.py and unit/test_a3_82.py.
- Units: 2215 OK, run by the gate on a detached worktree at 4112682b.
- Saved in .work/clean-room/r568/.

## Scans
- Diff token scan: no hits. Message scan: EXTI and PB14, names already cleared for the bench side.
- stock, V1.0.1, V2.0.1, factory: 0. **Removed asserts:** none.

## Content
- **The duty's end.** end_duty sends `{release: true}` after the judged points, and in the finally if the row raised. A refused release is named, not raised. The record is read after the release, then `{clear: true}`.
  - This matches emu's FIXTURES.md: clear drops only an arm not yet started, and a second duty arm while one runs is refused. The KT 100 arm can no longer meet a running duty.
  - T-A3-83 (d) releases before its clear too.
- **The load window.** load_point's window is [start_t_us, end_t_us], closed, so a point at either edge is inside. A record with no end fails "read after its end", as in f82g's 19808300 case.
- **The SWR trip, as I asked on f82g:**
  - The words are applied only once rf.log shows rf 1: keyed with a non-zero drive word, waited for up to 0.5 s of radio time, else a part with no_pass.
  - Forward and reverse are both set: 10 W and 3.6 W, so |G| = 0.6 and SWR 4.0, against tb's simulated S2 3.0 (encodings.pwr2, a unit). That is plain transmission-line arithmetic on the bench's own simulated value. The earlier 9 W reverse with forward 0 gave no valid ratio.
  - The words are held until rf.log shows RF off, or for TRIP_MS + 20 ms of radio time, with the HP packets going on. Then tb's reset is marked (t_reset).
  - RF off is read as a state, the earliest of: rf 0, drive word 0, PB14 low, or the FPGA's 0x01 frame clearing the transmit bit.
  - An RF off at or after t_reset is never credited. None before it is a fail, named with both times.
- **Units** cover the ratio and S2, the not-credited and the none-at-all cases, RF off as a state, duty_case's order (RF on, both words, hold, t_reset, then the reset), hold_until_off's two stops, the closed window, and the release before the read and the clear.
- (a) to (e) have no SWR case. SWR_TRIP and sensor.set appear only in duty_case.
- When the load or RF-on precondition is not met, the row is information, not judged (`pre`). So a spoiled run like f82g cannot pass or fail the SWR row.

## N1: the credited RF off is not tied to the trip's own unkey
- trip_point credits the first RF-off state after the word and before t_reset, whatever its cause. In this sequence (PTT held, retunes done, HP packets going on) the only expected cause is the trip.
- But a drive-word 0 written for another reason, or a fault's unkey, inside the 10 ms would be credited as the SWR reaction.
- Before this row counts for a keying candidate, check one of these:
  - the unkey reason (key.log, or status's unkey reason) is the SWR or reflected-power one;
  - or RF stays off from the credited point to t_reset, with no rf 1 between them.

  Either keeps a momentary drive 0 from passing as a trip.

## Clean-room
Test code on our own firmware, run on the emulator. The SWR level is the bench's own simulated S2 and physics. No stock behaviour.
