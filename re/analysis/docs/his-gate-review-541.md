# HIS gate review 541: spec/draft c8ce5f58..77fa90b2 (with 539)

Verdict: **CLEARED**, no findings. 539 F1 is closed. The range 0248cd14..77fa90b2 (c8ce5f58 and 77fa90b2) clears whole.
Cleared spec/draft head: 77fa90b2.

## Range
- c8ce5f58 is an ancestor of origin/spec/draft 77fa90b2. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+4 -1): analysis/radio-day-checklist.md.
- spec reports ff, lint 0 of 609 and trace 0.
- Saved in .work/clean-room/r541/.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.

## 539 F1, closed
The note now reads: cleared for a non-keying install on the radio bench only once fw-m4's host pin that FactsPending refuses every key path (PTT, the network key, CWX, `ATU_TUNE`) before any output moves is gate-reviewed. The gate's review of that pin then clears them. Until then they are not installed on the radio. Once cleared, it is for receive and management only, with the bench check right after the install as in c8ce5f58.

So **040ac513's release images are not cleared for the radio yet.** My review of fw-m4's pin clears them.

## Held: spec.cw-refused 6686aa01 (0155)
Held for ON8ST's word. spec reports it reworked to my (b) of 539: one admission check before any output moves; the emulator keying builds' one feature line; the DUC I&Q line; and T-B10-59 on the model. I review it when it is pushed.

## Clean-room
Spec text and bench conditions. No stock behaviour.
