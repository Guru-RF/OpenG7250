# HIS gate review 375: spec/draft 24f0cb80..5e1bd63d

Verdict: **CLEARED**, no findings.
Cleared spec/draft head: 5e1bd63d.

## Range
- 24f0cb80 is an ancestor of origin/spec/draft 5e1bd63d. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+8 -1): analysis/release-notes-r1.0-draft.md (section 4.3, and its status line).
- Saved in .work/clean-room/r375/.
- openg7250 reports ff, lint 0 of 609 and scan clean.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
- **The host note.** A `CLEAR_CALIBRATION` (outside a session, unarmed) compacts the store and holds the management loop for as long as that takes, about 1.33 s on the emulator. Nothing reads the management socket meanwhile, so a burst can overflow it. On the bench, the next `GET_CHALLENGE` was dropped 5 times.
- **The advice matches the spec.** The note tells hosts to retransmit every 500 ms and never in a burst, and says repeats are answered from the stored reply (0069). That matches A1.4: "a host SHOULD retransmit after 500 ms without a reply, at most 5 times". Five tries at 500 ms (2.5 s) span the 1.33 s hold.
- **No requirement moves.** B2.3 "Flash work" already exempts this work from the figures, and the note is in the release notes only.
- **Safety.** The command is refused while armed or keyed. With no session there is no stream and no key, so holding the management loop holds nothing that guards TX.
- **Clean-room.** A host note on our own firmware's behaviour, measured on our own emulator. No stock behaviour, no hardware fact.
