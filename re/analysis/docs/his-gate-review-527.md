# HIS gate review 527: tb/v1.1 61cadd2d..7a35a877 (T/R timing references)

Verdict: **FINDINGS**, one (F1, two parts). The cleared tb/v1.1 head stays 61cadd2d.

## Range
- 61cadd2d (cleared in 525) is an ancestor of origin/tb/v1.1 7a35a877. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Five files changed (+153 -13).
- Saved in .work/clean-room/r527/.
- **Units:** I ran the full discover on a detached checkout of 7a35a877, since removed: 2139 tests OK.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## What is right
- **(3) T-A3-11:** the next transmission is an element held 0.4 s, with its window 0.1 s past the release. `cap_readings` reads LIMIT_STATUS bit 2 (SWR, id 2) and names TLM_SWR beside SENSOR_VALID, P_min of 1 W and the words.
- **(2) settle_before_rf:** "RF on (rf 1) no earlier than `t_settle` after the last relay command", with no tolerance, in T-A3-76 over every key and in T-B10-51's case (4). The right check, as I asked on 28 Dec, but see F1 (b) for its reference.

## Finding
**F1. Both new T/R references are looser than the rule.** The rule (A3.9a item 4, 505) counts from the relay's own command, and the one settle (items 2, 3 and 3a) runs from "the last command". Which output drives the T/R relay is open (HIS 85: whether chain A's bit 7 is a T/R relay or a PA enable; which T/R line is SEND, P-SYS-8). So the strict reading takes the **last** of the candidate commands as the start, and the **first** return as the end.

**(a) T-B10-51 at `p_rf2_recommand` 0** (`tr_command_and_back`):
- It runs from "the first write ... that moves a line off its RX level" to "the first later write that moves a line back".
- In emu's trace the image writes the four T/R lines in one step, then chain A's frame with its T/R bit about 42 µs later (T-A3-51's placing).
- If the relay is chain A's bit 7, its own command is the later write, so first-to-first reads up to that gap longer than the relay's real wait. A return 30 µs too early would still pass.
- That is why tb's reference "explains" fw-m4's 11 µs. fw-m4's own fix (f73cc2ed) takes the end from the last relay command, chain A's latch after the T/R lines. So tb would now be looser than the firmware's own definition.
- **Fix:** measure from the **last** write among the key's first steps that commands a candidate (the four T/R lines' writes off RX, and chain A's frame with its T/R bit set), by seq, to the **first** later write returning any of them, and judge that against `t_settle`.

**(b) settle_before_rf:**
- The "last relay command" counts only chain A frames whose low-pass bits changed: "the T/R bit alone is not one".
- But the one settle runs from the last command of the band relays **and** the key sequence's T/R relay (2ba134a1). If a T/R-only frame (or a T/R line's write) comes after the last band frame, skipping it moves the start earlier, so RF can come less than `t_settle` after the true last command and still pass.
- **Fix:** take the last of the band frames, the T/R-bit frames and the T/R lines' writes before RF on as the last relay command. Since chain A's bit 7 may be the PA enable, counting it as a relay is the strict side.

Not keying-unsafe on 987f7d80's data so far (11 µs is inside `t_settle`'s margin), but these rows are the evidence for items 2, 4 and 7, so they must not be looser than the rule.

## Clean-room
Judging code. No stock behaviour.
