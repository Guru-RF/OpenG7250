# HIS gate review 31 — clean-room check of fw/v2-m3 37364d0a..f3f844ff and fw/v2-m4 15249aa2..78623d8f

Asked by openg7250 on 2026-12-10. The questions: does either range carry any
hardware fact beyond the cleared HIS at his/next a2409b1c, or any stock
behaviour?

Every commit has the on8st noreply address as author and committer.

**What is new.** Both ranges carry the fw/v2-m1 line up to 13fca427. That
line was cleared in reviews 21–24, 26 and 29, so only these commits are new:

| Range | Commit | Content |
| --- | --- | --- |
| m3 | 920a5629 | the merge of fw/v2-m1 13fca427 (empty under `--cc`) |
| m3 | 11229ad9 | decision 0131's `bias_safe` |
| m3 | c5d31d2b | the emu-keys feature |
| m3 | f3f844ff | the identity guard and the RF-off word |
| m4 | 78623d8f | decision 0130's counters |

m4's 78623d8f has 13fca427 as its only parent. Each new commit's diff is in
`.work/clean-room/r31/`.

| Commit | What it states | Source | Result |
| --- | --- | --- | --- |
| 11229ad9 bias_safe | at the first RF off that fails while RF was on, PB14 low first, then DAC channels 2, 7 and 8 to code 0, one word and one LD each; PB14 stays low on this path; the reasoning that either step alone gives VrefL and that RESET does not clear the shift register | HIS 85 at a2409b1c ("RESET and the 0 words, each alone"; safe-state order; channel map); A3.9a item 1c, 0131; Table A3-6b | HIS, spec |
| c5d31d2b emu-keys | its own feature, refused with measurement and emulator-fpga-bus, built as a check only, nothing in out/ or SHA256SUMS, TEST-marked lines | 0129 (a); ours | ours |
| f3f844ff identity guard | a 32-bit read of 0x58024BFC at every key, before the key sequence; the Main reads 0; only 0x4737454D lets a key go on; T-A3-80's RF-off word at 0x58024BF8, 0 = took | HIS 10 at a2409b1c (PWR block undefined space reads 0); the two values are the emulator's (0129), not hardware | HIS, ours |
| 78623d8f 0130 counters | rx_lost and rx_late; firmware counts its own late DRDY services; no hardware edge count, since no timer input takes PE10, EXTI10 starts no DMA, and the COMP2 route needs a fixed level on PE11, PB0 or PB2 (not known) | HIS 80 F4-Q6 and F4-Q7 (f5140969), spec Table M-6 | HIS, spec |

- No commit names a board pin or part beyond the cleared HIS. None names a
  register value, sequence or timing that the factory firmware chose.
- 11229ad9 follows HIS 85's new point exactly.
  - Order: PB14 low first, then the 0 words.
  - Holding PB14 low keeps every output at VrefL, whatever a later LD
    latches. That is the case HIS leaves open (a word latched while RESET is
    low), and it is resolved here on the safe side.
  - The bias words are code 0 only. Their one caller is guarded by
    forbidden.rs.
- f3f844ff depends on one HIS fact: undefined PWR space reads 0 on the Main
  (VERIFIED). On the radio, the identity check therefore always refuses, and
  the emu-keys build keys nothing there. The RF-off word reading 0 on the
  Main would say "RF off took". With no key ever taken, no RF is on, so that
  is safe.

## Nit

- **N1:** `board/app/src/emu_keys.rs` says "with no bus error and no side
  effect ([HIS] HIS 10, his/next a2409b1c)" in its module comment and in the
  SAFETY comment. HIS 10 now tags "no side effect" HIGH on its own (review 30
  N2). Write "no side effect (HIGH)" there, or leave it out. The safety
  argument rests only on "reads 0, no bus error".

## For a later review

The emu-keys build is described as having "simulated board values and pin
facts". c5d31d2b adds none yet ("Nothing in it yet"). When they come (S2-6),
the gate will check two things:
- No simulated pin fact can move an RF-section pin by any path that does not
  pass the identity check. This includes the unkey's safe levels and the TX
  path check.
- The simulated values are marked as the emulator's, as 0x4737454D is.

**fw/v2-m3 37364d0a..f3f844ff and fw/v2-m4 15249aa2..78623d8f: CLEARED**,
with nit N1. Neither range has a hardware fact beyond HIS a2409b1c or any
stock behaviour.
