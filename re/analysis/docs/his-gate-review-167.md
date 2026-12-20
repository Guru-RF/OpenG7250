# HIS gate review 167: fw/v2-m4 2a89969e..01b06310 (code part)

Date: 2026-12-20. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range and gaps

| Range | Start cleared in | Commits | Merges | Files | On origin |
|---|---|---|---|---|---|
| fw/v2-m4 2a89969e..01b06310 | review 166 | 1 | 0 | 4 (+171 -14) | 01b06310 |

2a89969e is an ancestor of 01b06310, and the commit is by on8st. The range does not touch
product/spec.

## 01b06310: the DDC0 slot after an empty 1027 check

- **The change.** read_hp_drained keeps `last`, which says whether the latest 1027 check handled
  a packet.
  - With DDC0 first, the slot follows only a check that found 1027 empty. If the last check
    handled packets, there is one more check first, and no slot at this check if that one handled
    packets too.
  - The drained flag returned to the tick site's gated slot follows the same rule.
  - Keyed beside a DUC stream, "drained" still means 1029 was found empty.
  - The safety tick is unchanged: it runs from any check, starts with end_if_link_down, and runs
    tick_key, then tick_limits, each with a check after it (F1's fix, review 166, stays in place).
- **Basis.** The basis is emu's F3 on 9e0edb2e-emu-ddc0 (hp_gap_max_us 1869, 2227 and 2838) and
  the firmware's own Python and Rust model in read_bounds.rs. These are emulator and firmware
  figures, not HIS facts.
- **The message's last remark.** It says that "96 and 192 under 2 ms wait on the core clock
  (gate's board check)". This points to the gate's core clock note of 2026-12-19. It names no
  core or crystal frequency, so it is not a leak.
- **Safety.** Only the order of DDC0 sends against 1027 checks changes. Nothing that keys or arms,
  no limit and no 0132 order is touched. The layout guards keep the gate, the drained ends and
  every check setting `last`.

## Checks

- **Token scan** (.work/clean-room/r167): no hits in the diff or in the commit message.
- No pin, no register, no stock behaviour.
- **Safety (0023, 0025):** not touched.
- **Full line,** repo g7250-fw-m4, file .work/logs/rgate-test-01b06310.log: test result: ok ×285,
  FAILED 0, FULL-LINE-OK, rgate: ended DONE code 0, and an ==COMMIT== line and rgate-job line
  that match the commit.

## Verdict

fw/v2-m4 01b06310 (code part): **CLEARED**, no findings.

Open: nothing.
