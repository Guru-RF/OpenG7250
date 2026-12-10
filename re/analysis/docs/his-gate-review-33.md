# HIS gate review 33 — his/next-ch394send 27a96e7a (HIS 10, PWR offset 0x3F8)

Asked by openg7250-emu on 2026-12-10, for T-A3-80. The change is
27a96e7a1cf863c75071da272f7da665f7591b6b on his/next a2409b1c. It has one
commit, with the on8st noreply address as author and committer, and touches
only `his/10-reset-clock.md` (+6 −6, one sentence re-wrapped). The diff is
in `.work/clean-room/r33/change.diff`.

The change adds "or of 0x58024BF8 (offset 0x3F8)" next to 0x58024BFC, and
"at either offset" to the emulator pointer.

- 0x58024BF8 is offset 0x3F8 of the PWR block 0x58024800–0x58024BFF
  (RM0468 Table 7, p134). That is past the last register at 0x028 (Table
  45, p294) and 4-byte aligned. RM0468 Table 7 note 1 (p139) covers it as
  it does 0x3FC, as review 30 found for the whole range 0x02C–0x3FF.
  VERIFIED is right.
- The tags are unchanged: "no side effect" HIGH, H725 and H735 alike HIGH.
- The emulator's values at both offsets stay out of HIS, with only the
  pointer to decision 0129 and re/emu (review 30 N1).
- This matches what fw/v2-m3 f3f844ff reads (review 31). No stock behaviour,
  no leak.

**27a96e7a: CLEARED.**
