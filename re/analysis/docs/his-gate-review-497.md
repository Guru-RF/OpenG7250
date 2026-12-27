# HIS gate review 497: spec/draft f16be97d..aec19fea

Verdict: **CLEARED**, no findings.
Cleared spec/draft head: aec19fea.

## Range
- f16be97d is an ancestor of origin/spec/draft aec19fea. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+13 -9): analysis/r1.0-pr-checklist.md, analysis/radio-day-checklist.md and analysis/release-notes-r1.0-draft.md.
- Saved in .work/clean-room/r497/.
- openg7250 reports ff, lint 0 of 609, trace 0 and scan clean.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
- **The A3.1b gap,** point (4) of my view of 27 Dec, appears in release notes 4.1 and the radio-day checklist as "Unkeyed relays not in the receive frequency's state (RX filters on the last TX band)":
  - a known deviation from A3.1b, open until P-RF-1's filter plan (HIS-07);
  - until then, the image never moves the RF-path relays unkeyed, so reception on another band goes through the last TX band's filters;
  - not a keying fault: no relay moves under RF, and the next key's band change settles as any relay move (A3.9a);
  - when P-RF-1 lands, the unkeyed wiring comes for all builds, with its own gate review and a keying-evidence rerun.
  - All as I put it. It also records why there is no emu-keys-only change: the evidence must stay on the release code path.
- **Checklist 5, release notes 6 and the status paragraph** name the set at 73a8d45a (490, cleared for the emulator only, carrying the console fix of 483) as the next keying candidate, judged on the j5 list plus T-B10-51 a hundred times and a count of the keying rows.
- **"08e38ede and 0cec9687 never key either".**
  - 0cec9687 is 453's.
  - For 08e38ede, I had said in 483 that the next candidate must include the console fix. 08e38ede carries the 276 µs masked span, and was cleared for the emulator only (463).
  - **I confirm "never keys" for 08e38ede as the gate's position.** It is the conservative reading of 483, and ad40e16e stays never-key from 453.

## Clean-room
Status text. No stock behaviour.
