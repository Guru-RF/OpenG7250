# HIS gate review 176

- Range: tb/v1.1 9171eab2..4e13d259 (one commit, no merges). 9171eab2 is an ancestor of 4e13d259.
- Cleared HIS base: his/next 40d38eb1.
- Verdict: **CLEARED, no findings.** Cleared tb head 4e13d259.

## The commit

4e13d259 changes T-A3-81's emulator path.

### WallKeepalive

- The owner's High Priority keepalive (run = 1, with the host's last hp_kw) now goes every 20 ms of host time, from a thread that calls no fixture. The interval is divided by Host.time_scale when the emulator runs faster.
- It replaces t_0142.RadioKeepalive, which paces by hw.observe and so stood still behind time.wait. The image then ended the keys by the keyed timeout: emu run a381 had 72 unkeys with reason 2.
- The emulation runs at or below real time, so 20 ms of host time is at most 20 ms of radio time.

### Other changes

- net.log is started before each trial and read after it, staying under its 100000-entry cap. judge_timeout uses the trial's own last High Priority packet.
- Key confirmation reads TX_STATE once more when the first read has no answer, and keeps what was read for each key that was not confirmed.
- A new information line reports the keys confirmed out of 100, TX_STATE for each unconfirmed key, and the number of keepalives sent.
- Units are included.

This is bench code only. No pin, register address, clock or format reaches the product side. TX_STATE and its bit 0 are spec registers already used in tb.

## Safety (0023, 0025): the keepalive thread

A thread that keeps sending High Priority packets with PTT held could keep a key alive past the test. So I checked how it ends:

- **Normal path.** `keepalives(False)` stops and joins the thread before `ptt(False)` and `h.stop()` (run = 0).
- **On an exception.** `with Host(...)` runs `Host.__exit__`, which closes the socket. The thread's next send raises OSError, and the thread returns within one 20 ms interval. The packets stop, and the image's keyed timeout ends any key. The `finally` block also resets the sensor.set readings.
- **If the thread itself fails** in any other way, it only stops sending, which is the safe direction.
- **Where it runs.** T-A3-81 is catalogued for the emulator only, on the emu-keys build, until a release build keys (Annex P).

## Scans

- The token scan of `git diff 9171eab2 4e13d259` gives 7 lines. All are TX_STATE test values in the units (0x1, 0x20000).
- The commit-message scan: no hits.
- No stock-firmware content and no local paths.
