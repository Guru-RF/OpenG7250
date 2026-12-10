# HIS gate review 44 — clean-room check of fw/v2-m1 b190eb39..8e8d34ad, fw/v2-m3 6d3b95ef..3d730c04, fw/v2-m4 25b5f69d..af7aea35, tb/v1.1 4a5c0b5..bf1ce28

Asked by openg7250 on 2026-12-10. The question: do these ranges carry any
hardware fact beyond his/next d3da8b9e?

All commits have the on8st noreply address as author and committer. The
diffs are in `.work/clean-room/r44/`.

**Scope.** Two gaps since the gate's last look were reviewed as well:
- fw/v2-m1 d1b59d7d..b190eb39 (`gap-m1.diff`):
  - 9fa8e8de, 3d0414fa and 0a738ebe: GET_STATS lists Table M-6 and the
    firmware's own 13 names;
  - b190eb39: build.sh's explicit release file list.
- fw/v2-m3 b106127d..6d3b95ef (`gap-m3.diff`): fw-m2's S1 to S3, the sums
  guard and a quote-aware `shell_code`.

| Range | What | Result |
| --- | --- | --- |
| m1 gap and e3e25fae..8e8d34ad | GET_STATS own names (idle_pass_max_us, step maxima, the 1027 read gap; "recover_chip after a CH394 reset" as a measurement-reset cause); build.sh's file list and exact-contents check; the forbidden.rs check that P2::cnc ends a session on a down link (B5.8); session tests; tools/boundary_mut.py | ours; the CH394 reset is HIS 40 as cleared |
| m3 6d3b95ef..3d730c04 | forbidden.rs guards; boundary_mut.py's second operator set and code end | ours |
| m4 e7fbb74c..af7aea35 | boundary_mut.py copies; 2a98eb88, a host test that `permit` opens with EMULATOR only while the identity reads, 0 keeping it closed (a per-thread host word) | ours; review 41's guard, now tested |
| tb bf1ce283 | T-B11-05, -17, -18 name the emu-ddc0 build: a skip naming it on an emulator without DDC0, blocked on P-RX-2 on the radio as before | ours |

- No pin, register, address or part beyond the cleared HIS.
- No factory sequence, value or timing.
- tb/v1.1 bf1ce28 carries no new copy of the spec. Review 43's tb item, the
  0134 note's DDC0 offset line, stays open until tb's next import from
  spec/draft.

**All four ranges, and the two gaps: CLEARED.** No hardware fact beyond
his/next d3da8b9e.
