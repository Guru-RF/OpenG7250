# HIS gate review 459: tb/v1.1 3cf988f7..2668fcc2

Verdict: **CLEARED**, no findings, one note (N1).
Cleared tb/v1.1 head: 2668fcc2.

## Range
- 3cf988f7 is an ancestor of origin/tb/v1.1 2668fcc2. Two commits (a8e493d6, 2668fcc2), no merges.
- Author and committer are on8st <258096273+on8st@users.noreply.github.com> on both.
- Saved in .work/clean-room/r459/.
- **Units:** I ran the full discover on a detached checkout of 2668fcc2, since removed: 2019 tests OK.

## Scans
- Diff token scan: no hits. Message scan: "latch" and "MHz", the spec's terms.
- stock, V1.0.1, V2.0.1, factory: 0. The scan shows only the catalogue hash.
- Removed asserts: `cw.rx` now lists four cases (the new case 4). The other removed line is spec prose in the import.

## Content
- **a8e493d6.** tb's product/spec tree is ceb595ac, identical to spec/draft 9308a1ad's (cleared in 456).
- **2668fcc2, T-B10-51 under B10.5a's one settle:**
  - **Case (2):** names the relay move and its settle window (the first relay or relay_word after the press, + `t_settle`, as key-on's earliest). It checks that the release came before key-on (the case's plan), then judges "no element, no RF, nothing latched over 300 ms" from cw.log or key.log and rf.log, with the window in the detail. This is the row as 9308a1ad states it, and the case that failed in the count on 0cec9687.
  - **Case (4), new:** the same DUC0 move with the dot held 45 ms, through the settle, is sent whole, as one mark of the dot's length (B10.5a, "only an element still held then is sent whole").
  - **The PTT case, new** (break-in clear): a key that moves the relays, released 5 ms later inside the settle. It checks the release before key-on, then no rf 1 or key 1 over 300 ms, and TX_STATE unkeyed. This is the case 453 asked fw-m4 to cover, now on the bench too.
  - Using `t_settle` alone for key-on's earliest is the strict side for the "released before key-on" check, since the settle in force can only be longer.
- **The model:** T-B10-51 U pass, L skip, S pass.

## Note
- **N1. Case (4) lacks its plan check.** Case (2) and the PTT case check that the release came before key-on. Case (4) does not check that its release came after key-on (`rel4 > kon4`).
  - Without it, a slow run where the 45 ms hold ended inside the settle would fail case (4) on a correct image, since the right result there is no element.
  - It cannot pass a faulty one.
  - Likewise, where rf.log shows no relay move (`rm` None), the case's premise is unverified and the main check still judges. A part would be the honest result there.
  - Add `rel4 > kon4` as case (4)'s plan check, and make an unseen relay move a part, in tb's next commit. Not blocking.

## Clean-room
Judging code and the spec import. No stock behaviour.
