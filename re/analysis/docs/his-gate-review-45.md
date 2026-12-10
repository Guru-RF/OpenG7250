# HIS gate review 45 — clean-room check of fw/v2-m1 d27e217a..dc502c27, fw/v2-m4 cf1934ab..07c0d40d, spec/draft b7d6d47..dc9f014

Asked by openg7250 on 2026-12-10. The question: do these ranges carry any
hardware fact beyond his/next d3da8b9e?

All commits have the on8st noreply address as author and committer. The
diffs are in `.work/clean-room/r45/`.

**Scope.** Two gaps since review 44 were reviewed as well:
- fw/v2-m1 8e8d34ad..d27e217a (`gap-m1.diff`): d27e217a, the re-audit's
  board-only rows pinned as text;
- fw/v2-m4 af7aea35..cf1934ab (`gap-m4.diff`):
  - 44c82f19: ddc0_path tests over a key sequence over passes;
  - 7fcc8bab: the key frame's clear counts an absorbed overflow as a loss;
  - cf1934ab: the hold mark removed, under spec b7d6d47's B11.7.

| Range | What | Result |
| --- | --- | --- |
| m1 d27e217a, 4b00083e, dc502c27 | forbidden.rs board-only rows as text, among them "goes through close_sent (HIS 40)" and the flash wait's IWDG feed with key 0xAAAA (RM0468, as review 24); unasked records with one shared entry for untracked destinations; forbidden's literal-aware scan | ours; the HIS 40 and RM0468 facts as cleared |
| m4 44c82f19, 7fcc8bab, cf1934ab, 07c0d40d | DDC0 ring tests (16 DRDYs about 13 ms over 40 passes at 48 kHz; 4 samples per DRDY at 192 kS/s); overflow accounting by B11.7; clippy fixes | ours; DRDY at about 48 kHz and the rate table are HIS 80 (MEDIUM) |
| spec dc9f014f | B4.4 item 2 and 0133: the floor stays 4 tracked destinations, an optional shared entry for the rest | spec |

- No pin, register, address or part beyond the cleared HIS.
- No factory sequence, value or timing.

**All three ranges, and the two gaps: CLEARED.** No hardware fact beyond
his/next d3da8b9e.
