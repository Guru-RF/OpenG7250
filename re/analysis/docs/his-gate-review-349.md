# HIS gate review 349: spec/draft 81711261..c2232be0

Verdict: **CLEARED**, no findings. Calling the change editorial is right. One note (N1).
Cleared spec/draft head: c2232be0.

## Range
- 81711261 is an ancestor of origin/spec/draft c2232be0. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+14 -2): spec/network-interface.md (B10.5, T-A3-81) and spec/CHANGELOG.md.
- Saved in .work/clean-room/r349/.
- openg7250 reports ff ok, lint 0 of 609, trace 0, regmap clean and scan clean.

## Scans
- Diff token scan: only the T-A3-81 row as context.
- Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Is it editorial?
Yes. No requirement moves.
- **Reference point.** B10.5 already read "If no High Priority packet from the owner *arrives* within `KEYED_TIMEOUT`". Arrival was already the reference, and the new sentence names it for both bounds.
- **The read wait.** A3.10 already says the keyed timeout MUST meet its timing under any load and load "MUST NOT delay an unkey". So the up-to-10 ms read wait beside a DUC stream (B2.3) could never widen the +10 ms. The text now says so where the tolerance stands.
- **Where arrival is counted.** "Arrival in port 1027's socket, found by a check" is how B2.3 "Beside a DUC stream" item 1 already counts arrival.
- **Timing from the check.** This is an allowance, not a new duty. A check is never before the arrival, so the lower bound holds, and the upper bound is unchanged.
- **T-A3-81 (a).** The test now counts from the last packet's arrival with the same words. On the emulator, arrival is the packet entering the socket: the bench's send where no transit is added, else the transit named in the run. That defines the test's reference and changes no bound.
- **Other values.** Neither bound, nor `KEYED_TIMEOUT`'s range or default, nor the stall backstop (`KEYED_TIMEOUT` + 20 ms, "acted on by the key path") changes.

## Safety
- The tolerance gets no wider, and the new text closes a reading under which a late read could have delayed the unkey.
- The backstop of A3.6 "Stall while keyed" is untouched.
- 0023, 0025, D1 and D2 are not touched.

## Clean-room
Timing reference only, on our own spec terms. No stock behaviour and no hardware fact.

## Note
- **N1. "Never early" holds only for the packet the check found.**
  - The new sentence says timing from the check "is never before the arrival", so the unkey is never early. That is true for the packet the check found.
  - The MUST NOT unkey before `KEYED_TIMEOUT` counts from the owner's *last* packet. A newer packet may already sit in port 1027's socket, unchecked, because beside a DUC stream the read may wait up to 10 ms.
  - Example: packet P1 is found at check c1, and packet P2 arrives at c1 + `KEYED_TIMEOUT` − 5 ms. An unkey at c1 + `KEYED_TIMEOUT` would then be early against P2.
  - That is the safe direction, but it breaks the lower bound.
  - Suggested sentence: "before acting on the timeout the firmware checks port 1027's socket (a check of the received size is enough, B2.3 item 1)".
  - T-A3-81 (a) cannot see this, because the packets stop. A firmware or tb case with a packet arriving inside the last 10 ms before the timeout would show it.
