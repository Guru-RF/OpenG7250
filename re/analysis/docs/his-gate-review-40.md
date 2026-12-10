# HIS gate review 40 — clean-room check of fw/v2-m1 9ce407a0..d1b59d7d and tb/v1.1 3b96bdb..2a4520a

Asked by openg7250 on 2026-12-10. The question: do these ranges carry any
hardware fact beyond his/next d3da8b9e?

Every commit has the on8st noreply address as author and committer. The
diffs are in `.work/clean-room/r40/`.

## fw/v2-m1 9ce407a0..d1b59d7d: four cherry-picks of fw-m4's commits

`git patch-id --stable` matches each one to its fw-m4 original:

| m1 | fw-m4 original | patch id | Gated before |
| --- | --- | --- | --- |
| 2aad69f0 | 78623d8f (0130 counters) | c9112ba726d8 | review 31, CLEARED |
| b11d859e | fb6f1a36 (ddc0_path test: no DDC0 packet after a stop, the standby or a link loss, 0132) | 01323a9de0cd | here |
| 60bc7b0c | 0f0e5d55 (ddc doc: the three ways `udp_send` loses a DDC0 packet) | 17bdceb6d972 | here |
| d1b59d7d | 6b266ad7 (planned against unintended ring discards) | 4694849f257c | review 38, CLEARED |

- **b11d859e:** a host test. It covers spec B5.4 and B5.6, B5.8, 0132's
  100 ms bound, and B2.3's 2 ms check of port 1027. It has no hardware
  content.
- **60bc7b0c:** the doc names our own driver's three errors.
  - TooLarge: the socket's free transmit buffer is too small.
  - Busy: the previous SEND has not ended, with an ARP under way.
  - SendTimeout: the previous packet was lost to an unanswered ARP.

  These are our driver's terms, resting on HIS 40 F2-Q6, which is already
  cleared (SEND completion, INT_TIMEOUT at an ARP time-out).

## tb/v1.1 3b96bdb..2a4520a

- **23c00c3d, the fixture table** (`testbench/docs/testlist-format.md`): it
  documents three emulator fixtures as emu words them, `rx.overrun`,
  `rx.late` and `rf_off.fail`. The PWR 0x3F8 word is cited to HIS 10. These
  are emulator fixtures, not hardware facts.
- **2a4520a9, T-A3-80 on emu-keys:** it judges item 1c's order from the
  build's `TEST emu-keys step:` log. On a build that drives pins, it judges
  from hw.trace instead: bias 2, 7, 8 at 0 and PB14 low first, then SEND,
  T/R and chain A. That is HIS 85 and spec A3.9a item 1c, as cleared.

## Nit

- **N1:** the fixture table, `t_rx_loss.py` and the test text still name the
  DDC0 socket's register "TX_FSR". Review 36 L7 had emu's answers use the
  CH394's own name, Sn_TX_FS (0x0020, CH394DS1 V1.2 §7.2, p19), which is
  the datasheet HIS 40 cites. TX_FSR is the public W5500 name, so this is
  not a leak, only consistency.

**fw/v2-m1 9ce407a0..d1b59d7d and tb/v1.1 3b96bdb..2a4520a: CLEARED**, with
nit N1. No hardware fact beyond his/next d3da8b9e, and no stock behaviour.
