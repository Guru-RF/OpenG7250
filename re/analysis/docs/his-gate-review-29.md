# HIS gate review 29 — clean-room check of fw/v2-m1 fb569f9d..13fca427

Asked by openg7250 on 2026-12-09. The question: does the range carry any
hardware fact beyond the cleared HIS at his/next f5140969?

The range has four commits and no merges: 6849d135, c6aaa53c, db1c2f94 and
13fca427. All four have the on8st noreply address as author and committer.
The diff is in `.work/clean-room/r29/range.diff` (8 files, +347 −55).

| Commit | What it states | Source | Result |
| --- | --- | --- | --- |
| 6849d135 SEND_END_MS citation, retry-register scan | RTIME 0x0019 and RCN 0x001B at their defaults, 200 ms and 8; an unanswered ARP 1.8 to 2.0 s; "RCN counts ARP repeats" HIGH, 8 or 9 open; a forbidden.rs scan that no code writes either register | HIS 40 8de5214c (CH394DS1 §7.1.11, §7.1.12); review 26 N1, N2 | HIS, ours |
| c6aaa53c send-wait per SEND; the link after the reset | a per-socket SEND count; the bound counts from each SEND; the software reset written first; access 12–19 ms after MODE bit 7; the link taken as down until PHY_CFG bit 0 shows it up; no DHCP message from 7251 when the borrow fails | HIS 40 1cc7d87e (CH394DS1 table 10-6, tables 7-1 and 7-6); fw-m2's B1, B2, P1 | HIS, ours |
| db1c2f94 link-local reply-cap tests | IDENTIFY total 50 per second, 20 per source, 10 outside the subnet; 10.99.0.20 ports 33200–33219 | spec A1.10, 0111 item 3; emu's T-A1-42 run on c6aaa53c (our image in our model) | spec, test fixtures |
| 13fca427 shared per-source window | sources without a table entry share one window of the per-source limit | spec A1.10; our design (decision 0133 proposed) | host protocol |

- No commit names a board pin, a board part beyond the CH394 of HIS 40, an
  address of the radio's FPGA or RF parts, or anything the factory firmware
  does.
- The CH394 facts used are those of the cleared HIS 40 and nothing beyond
  them. They are the RTIME and RCN addresses and defaults, the 12–19 ms
  access time, MODE bit 7, and PHY_CFG bit 0. The code says plainly what HIS
  40 leaves unknown: whether the reset drops the link, and its duration (the
  200 ms wait is the firmware's own choice).
- The new citations, 8de5214c and 1cc7d87e, both lie on his/next at
  f5140969. The wording follows the cleared text: RCN's repeats are HIGH,
  with 8 or 9 left open.
- The IP addresses and ports in the tests are fixtures and emulator data.

Seen while reading, not a finding. After the reset, the firmware waits
200 ms and probes the version register. It then sets the link down and
reads PHY_CFG straight away. If bit 0 still reads 1 at that point (a stale
state before a renegotiation, the question HIS 90 F2-Q6 check (c) asks),
the link is taken as up again at once. That meets HIS 40's wording ("until
PHY_CFG bit 0 shows it up"). Check (c) on the radio will tell whether a
short hold-off is worth adding; nothing is needed before then.

**fw/v2-m1 fb569f9d..13fca427: CLEARED.** It has no hardware fact beyond HIS
f5140969 and no stock behaviour.
