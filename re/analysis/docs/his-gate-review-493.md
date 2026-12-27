# HIS gate review 493: tb/v1.1 3ce9f9e6..fc223ec6 (group A on the emulator, EmuKept)

Verdict: **CLEARED**, no findings. openg7250's question is answered below: none of the rows judges the watchdog in the kept span.
Cleared tb/v1.1 head: fc223ec6.

## Range
- 3ce9f9e6 (cleared in 492) is an ancestor of origin/tb/v1.1 fc223ec6. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Seven files changed (+155 -25).
- Saved in .work/clean-room/r493/.
- **Units:** I ran the full discover on a detached checkout of fc223ec6, since removed: 2097 tests OK.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
- **Group A also runs on the emulator:** T-A1-02, -05, -27, -33, -38, -52, -110, T-A2-14, T-B3-27, -28, T-B5-04 and T-B7-05. The radio side is unchanged. The catalogue merges host and emulator targets, keeping each row's notes and needs.
- **T-A1-05 and -33** arm through `armed_owner` on the emulator, since `armed_session` blocks where TX bit 4 is 0.
- Every emulator row names its limit: "judged by the registers and pushes, no RF measured".

## EmuKept: does any row judge the watchdog in the kept span?
EmuKept sends a High Priority keepalive every 100 ms, carrying the state last sent (PTT included), during the management round trips of an armed or keyed session, on the emulator only. It only sends.

I read each row that uses it (spec):
- **T-A1-02** (keyed half): no management request keys, arms, loosens a limit or switches a relay; `RESTART`, `FACTORY_RESET`, `SWITCH_LEVEL` and a C-3 change while armed and keyed unkey and disarm in A3.2's order; every other request leaves `TX_STATE` and `TX_ARM_STATE` unchanged.
- **T-A1-05:** an update is refused while armed or transmitting.
- **T-A1-27:** `ROLLBACK` while armed, and while keyed, is refused with status 50, with no change.
- **T-A1-33:** `UPDATE_STATUS` while armed and keyed gets 0, the other update commands get 50, with no change.
- **T-A1-38** (`SWITCH_LEVEL` case): the unkeyed and drop pushes leave before the management reply.
- **T-A1-52:** foreign-image, `RETURN_TO_STOCK` and `ENTER_VENDOR_RECOVERY` refusals with no change.
- **T-A1-110:** `SET_CONFIG` C-2 or C-7 only gets 50 with no change; with C-3 it unkeys, drops the arm with `MAINTENANCE`, and writes.

**None of them judges the 1 s session watchdog or the keyed timeout.** Each judges what a management request does, or does not do, to the key and the arm. The keepalive is what lets a slow emulator hold the armed or keyed state across the request (ek30, as T-A1-25), so the request's own effect can be seen.

Two things would have made it mask a fault. Neither applies:
- **An unkey the request should not cause,** hidden by a later keepalive with PTT 1. Each row is judged by the `TX_STATE` and `TX_ARM_STATE` pushes as well as the registers, so an unkey in the span shows as a push. And a held PTT is no new edge, so it cannot re-key after an unkey (A3.1a, B11.6a).
- **A re-key after a request that should unkey and disarm** (the RESTART, FACTORY_RESET, SWITCH_LEVEL and C-3 cases). The arm is dropped, and no key comes without it (A3.1a).

**T-A1-38's RESTART case** does not use EmuKept. That is right: its retransmission during the wait for RF gone and its single reset are timing claims in that span.

## Clean-room
Judging code. No stock behaviour.
