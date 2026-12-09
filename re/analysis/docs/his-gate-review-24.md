# HIS gate review 24 — clean-room check of fw/v2-m1 6476de22..7ceae91b

Asked by openg7250 on 2026-12-09. The question: does the range carry any
hardware fact beyond the cleared HIS at his/next 0fee9341?

The range has four commits and no merges: 5e7b888a, 023271d5, 082f2813 and
7ceae91b. All four have the on8st noreply address as author and committer.
The diff is in `.work/clean-room/r24/range.diff`.

| Commit | What it states | Source | Result |
| --- | --- | --- | --- |
| 5e7b888a unasked records | 1 s spacing per destination; 4 destinations, as A1.4's hosts | spec B4.4 item 2, A1.4, T-B4-15 | host protocol |
| 023271d5 A1.3 conflict line | the General packet's port fields; 7251 is the management port; LINK_STATUS bit 17 | spec A1.3, Tables B2-1 and B7-1, Annex X1 D21 | host protocol |
| 082f2813 timekeep, saturating time | 64 core cycles per µs (HSI 64 MHz); a 16-bit µs timer; masked spans up to the flash limit | MCU clock (our clock choice); our own time driver | MCU and ours |
| 7ceae91b flash wait past the limit | a CPU fetch from a bank being erased or programmed stalls until the operation ends; BSY in FLASH_SR1; LOCK in FLASH_CR1; IWDG reload key 0xAAAA; a sector erase can outlast the 2 s IWDG | RM0468 (flash, IWDG) and the H72x datasheet's erase time; the 2 s IWDG and LIMIT_MS = 8 s are ours (0065, 0081) | MCU facts and ours |

- No commit names a board pin, a part on the board, an address of the
  radio's peripherals, or anything the factory firmware does.
- The `192.168.1.x` addresses and the 7252 in the tests are fixtures.

Safety, seen while reading and not asked. After LIMIT_MS, 7ceae91b keeps
the masked wait in RAM and stops refreshing the IWDG and taking the A3.6b
samples.
- Before this change, the hardware's fetch stall gave the same thing: no
  code ran until the operation ended.
- A late end is answered with 55 at once, and an end that never comes is the
  watchdog reset, which brings back the safe state at reset.
- The pins are not touched in that wait, and they stay as they were for at
  most the 2 s IWDG.

**fw/v2-m1 6476de22..7ceae91b: CLEARED.** It has no hardware fact beyond HIS
0fee9341 and no stock behaviour.
