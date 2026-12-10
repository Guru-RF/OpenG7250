# HIS gate review 43 — clean-room check of tb/v1.1 12fa0ca..4a5c0b5, spec/draft c36e5d0..bfa28b0, fw/v2-m3 20fd60e6..b106127d

Asked by openg7250 on 2026-12-10. The question: do these ranges carry any
hardware fact beyond his/next d3da8b9e?

All commits have the on8st noreply address as author and committer. The
diffs are in `.work/clean-room/r43/`.

| Range | What | Result |
| --- | --- | --- |
| fw/v2-m3 b106127d | forbidden.rs: `shell_code` cuts a shell comment only where the shell starts one; build.sh guards use it | ours |
| spec/draft b4b92905, bfa28b0a | Annex P "Emulator test builds": the shared rules of the 0129 and 0134 builds; the emu-keys build named in the "needs the TX path" tests | spec; the guard, the test-image mark and "the HIS's unknowns stay unknown" restate what reviews 32 to 42 cleared |
| tb/v1.1 4a5c0b59 m4-evidence | the E-PINS list | same as review 39's list: each simulated fact with the HIS fact and tag it stands in for, cleared |
| tb/v1.1 4a5c0b59 0134 "Source of the simulated values" | H1 to H6 | faithful to review 36's cleared answers (v2): the latch edge, byte 23 bits 0–1 and which value is I each marked "the model's choice"; big-endian HIS 80 MEDIUM; "emulator behaviour stays out of the HIS" (review 37) |
| spec/draft 2660af74 and its tb copy | "the host's DDC0 tuning word (B6.8) stays at offset 1 **as in any build**" | **W1** |
| tb/v1.1 test code | emu-keys skips, T-A3-80 wording | ours |

## W1 — "offset 1 as in any build" states which word is DDC0

The 0134 note (spec/draft 2660af74, `decisions/0134…md` line 99, and the tb
copy) says the host's DDC0 tuning word "stays at offset 1 as in any build".

That is not so:
- HIS 80 F4-Q3 leaves it open: "offsets 1 and 5 each set a receive-path
  tuning frequency", and which one is DDC0 is not known.
- The spec's own Annex P makes it a unit value. P-RX-2 holds "which tuning
  word (offset 1 or 5) is DDC0".
- In the emu-ddc0 build, offset 1 is the simulated P-RX-2's choice
  (`EMULATOR_PRX2.ddc0_offset: 1`). In a release it is whatever the unit's
  P-RX-2 says.

Written as "as in any build", it reads as a fact about the radio that the
HIS does not give.

**Fix (spec, and its tb copy):** "the host's DDC0 tuning word goes to the
offset the simulated P-RX-2 names, offset 1 (the build's choice; on the
radio P-RX-2 says which of offsets 1 and 5 is DDC0, HIS 80 F4-Q3)". It is
still written again at each retune, so T-B11-17's path stands.

The same phrase is in fw/v2-m4's `crates/safety/src/rx_frame.rs` doc of
`EMULATOR_PRX2`, lines 58–59: "The DDC0 word at offset 1 is the host's
(B3.8), **as in every build**". That came in c0a7cb2e and its follow-up, and
**review 41 missed it**. Same fix there (fw-m4), and review 41's record is
corrected by this note.

"384 kS/s is not offered (P-NET-1, as in every build)" is right: that one
is the spec's.

## Nit

- **N1:** 0134 and Annex P cite "gate review 36 (gate/review-2 a941c809)".
  a941c809 is review 37's diff check. Review 36's clearance of the v2
  answers is 37dce61a; both are on origin. Cite 37dce61a for review 36, or
  cite both.

**Findings W1 and N1.** Everything else is cleared: no other hardware fact
beyond his/next d3da8b9e, and no stock behaviour. With W1 fixed in spec,
the tb copy and the rx_frame.rs doc, a diff check is enough.

## Diff check of the spec fix, bfa28b0..5361119

Two commits, with the on8st noreply address as author and committer. The
diff is in `.work/clean-room/r43/fix-spec.diff`.

- **53611192: W1 fixed in spec.** The 0134 note now reads "goes to the
  offset the simulated P-RX-2 names, offset 1 (the build's choice; on the
  radio P-RX-2 says which of offsets 1 and 5 is DDC0's, a unit value, [HIS]
  HIS 80 F4-Q3)". The CHANGELOG records it.
- **53611192: N1 fixed.** 0134 and Annex P now cite review 36 as 37dce61a.
- **96923eba:** "Applied" lines for decisions 0129–0134, with their
  acceptance commits. Housekeeping, no hardware content.

**spec/draft bfa28b0..5361119: CLEARED.**

Still open for review 43:
- the tb/v1.1 copy of 0134, at its next sync from spec/draft;
- fw-m4's `rx_frame.rs` lines 58–59, "as in every build".

Each gets a diff check when it comes.

## Diff check of fw-m4's fix, fw/v2-m4 92aea5a7..25b5f69d

Two commits, with the on8st noreply address as author and committer. The
diffs are in `.work/clean-room/r43/` (`fix-fw.diff`, `merge-e672f935.diff`).

- **25b5f69d: W1 fixed in fw.** `EMULATOR_PRX2`'s doc in
  `crates/safety/src/rx_frame.rs` now reads "goes to the offset this
  simulated P-RX-2 names, offset 1: the build's choice; on the radio P-RX-2
  says which of offsets 1 and 5 is DDC0 ([HIS] HIS 80 F4-Q3; gate review 43
  W1)". This also closes the slip in review 41.
- **25b5f69d, the rest:**
  - the build.sh guards use `shell_code` (b106127d);
  - the store map gains an `[emu_ddc0]` section, as `[emu_keys]` has.

  Both are ours.
- **e672f935:** the merge of fw/v2-m3 b106127d, which is cleared above. Its
  build.sh and forbidden.rs resolutions are build plumbing only.

**fw/v2-m4 92aea5a7..25b5f69d: CLEARED.** Review 43 is closed in spec and
fw. tb/v1.1's copy of the 0134 note follows with tb's next import from
spec/draft, and gets a check in the review of that import.

## Diff check of tb's copy, tb/v1.1 bf1ce28..0731ef2

One commit, 0731ef2f, with the on8st noreply address as author and
committer. It is product/spec imported from spec/draft b7d6d47. The diff is
in `.work/clean-room/r43/tb-copy.diff`.

- The 0134 note's lines 101–107 in tb match spec 5361119 word for word. tb's
  0134 and network-interface.md do not differ from b7d6d47 at all.
- "as in any build" and "as in every build" appear nowhere in tb's product
  or testbench trees (`git grep` at 0731ef2).
- tb's own offset-1 texts describe only the simulated P-RX-2: refmodel
  `simulated-values.md`, `prx2.rs` and `t_mgmt.simulated_prx2`. The
  receive-word check in `t_p2.py` says "offset 1 or 5; HIS 80".
- What b7d6d47 adds beyond 5361119 is spec B11.7 wording: "holds the
  reading off" means the sequence itself stopped the reading. No hardware
  content.

**tb/v1.1 bf1ce28..0731ef2: CLEARED. Review 43 is closed in spec, fw and
tb.**
