# HIS gate review 292: tb/v1.1 c872817a..bce46b76

Requested by openg7250 on 2026-12-25 as review 290's follow-up for F1. One commit, pushed,
product side (the test bench).

## Range checks
- c872817a (reviewed in 290, held by its F1) is an ancestor of bce46b76. d4883c61 (the cleared
  tb head) is an ancestor of both. The range has one commit and no merges. origin/tb/v1.1 is
  bce46b76. Author and committer are on8st.
- 2 files changed, 89 lines in and 2 out: `t_dhcp_keyed.py` and its unit file.
- Saved for the record: .work/clean-room/r292/diff.txt and msgs.txt.

## Against review 290 F1
- `no_reset_after(events, boots)` counts hw.trace's boot events at the judge. Any boot event
  beyond `boots`, the count `boot_count` read at start(), fails. `judge_no_reset` makes that a
  check of its own, "no reset after the event".
- AddrTiming.judge and StoreTiming.judge call it after their timing checks. The existing checks
  are unchanged.
  - So T-A1-35's events, and T-A1-30's address case and C-3 case, now each fail on an
    unexpected reset inside the event.
- Where the count at start is unknown (no trace then), it is a part, never a pass.
  - The judges' early returns (missing fixtures, no hw.trace) were parts already. They come
    before this check, so no path ends in a pass without it.
- Six units (NoResetAfter):
  - on the dedd9601 T-A1-35 events (BootOfTheEvent.EVENTS), a boot after the start fails and
    no boot passes;
  - the unknown count is None, and becomes a part;
  - both judges are exercised with one boot and with two boots at start.
- F1 is closed.

## Clean room
- No HIS fact. Only bench logic over hw.trace's boot events changes.
- No stock behaviour is described.
- **Token scan:** no hits.
- **Commit-message scan:** no hits.
- **Stock words:** none.
- **Safety under 0023 and 0025:** unchanged. The bench only becomes stricter.

## Findings
None.

## Verdict
CLEARED, no findings. Review 290 F1 is closed. The cleared tb head is bce46b76, which covers
d4883c61..c872817a (review 290) and this commit.
