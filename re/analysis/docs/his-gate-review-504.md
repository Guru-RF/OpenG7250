# HIS gate review 504: spec/draft 70abc7dd..2ba134a1 (A3.9a item 4 inside the one settle)

Verdict: **CLEARED**, no findings, one note (N1).
Cleared spec/draft head: 2ba134a1.

## Range
- 70abc7dd (cleared in 503) is an ancestor of origin/spec/draft 2ba134a1. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+11 -1): spec/network-interface.md (A3.9a item 4) and spec/CHANGELOG.md.
- Saved in .work/clean-room/r504/.
- openg7250 reports ff, lint 0 of 609, trace 0 and scan clean.

## Scans
- Diff token scan: no hits. Message scan: "bias", our own term.
- stock, V1.0.1, V2.0.1, factory: 0.

## Content
A3.9a item 4 now says: where the key needs an RF-path change, "these first steps (the bias and chain A leaving their safe levels, the T/R relay and the RX attenuator during TX to their TX position) may be commanded with the band relays, inside the one settle of items 2, 3 and 3a, with no second settle; the key of A3.1a (B10.5a's key-on) is then the end of that settle, and a request released before it gives the key up: the pins return to their safe levels in the order of an unkey, with no SEND and no RF".

- **It states what 9308a1ad and ed0cc27 already allow** (the T/R relay commanded with the band relays, the bias settle run at once), and names the key's moment for B10.5 (503).
- **Safety holds:**
  - no SEND and no RF before the settle ends, so no relay moves under RF;
  - a release before it gives the key up, with nothing latched (B10.5a, A3.1a);
  - the safe levels come back in unkey order (A3.6, A3.9a item 4).
- **It settles fw-m4's placement (A) of T-B10-51's PTT case on 73a8d45a.** The image's T/R bit, bias and PA10 inside the settle are allowed, and tb must judge RF, SEND and the give-up, not chain A's T/R bit.
- **T-B10-32,** as spec answered: start at the key of A3.1a, end at RF off. 125.9 ms is the end of the unkey sequence.

## Note
- **N1. Commanding the T/R relay back before it has settled.** A release 5 ms into the settle makes the give-up command the T/R relay (and the band relays' next state, if any) back before `t_settle` has run from its last command. Whether a relay may be commanded again before it has settled is HIS-07's open question. The firmware has `Timing::recommand_before_settled` for it.
  - "In the order of an unkey" says the order, not that wait.
  - Add: "a relay commanded within its settle is commanded back only once that settle has run, unless HIS-07 allows a re-command before it (`recommand_before_settled`)".
  - There is no RF in that window, so it is about the relay's own rating, not hot switching. But a part of this matrix's kind fails by repeated re-commands.
  - fw-m4's answer on the image's give-up decides whether that is a fix too.
  - Next commit. Not blocking.

## Clean-room
Spec text. No stock behaviour.
