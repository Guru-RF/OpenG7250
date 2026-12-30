# HIS gate review 561: tb/v1.1 fdd57bf9..df347ffe (560 N1, N2)

Verdict: **CLEARED**, no findings. 560 N1 and N2 are closed. Cleared tb/v1.1 head: df347ffe.

## Range
- fdd57bf9 is an ancestor of origin/tb/v1.1 df347ffe. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+26 -5): t_radio_bodies.py and unit/test_b6_09_flash_pause.py.
- Units: 2206 OK, run by the gate on a detached worktree at df347ffe.
- Saved in .work/clean-room/r561/.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- **Removed asserts:** one, the old "no check without the window" assert. It is replaced by a stricter unit that also asserts no_pass and the part's text, for either missing edge.

## Content
- **560 N1, closed.** The check's name states its resolution once: "resolution about one management round trip unjudged at each edge". The docstring gives the reason: the arm lands before armed_at's answer, and the disarm lands after its request. A unit pins the text.
- **560 N2, closed.** When flash.log is offered and either window time is None, the check is a part: "breach window not read (hw.observe t_us at the arm X, at the disarm Y), not judged". It sets no_pass and returns before any reading, so the row cannot pass. Without flash.log nothing is made, as before.

## Clean-room
Test code on our own firmware, run on the emulator. No stock behaviour.
