# HIS gate review 326: tb/v1.1 d48c2be5..6ca86893

Requested by openg7250 on 2026-12-25. Two pushed commits on the product side (the bench):
- 3e2a18fb imports spec 258129ae with the catalogue;
- 6ca86893 makes T-A3-79 use trigger A, the host's drive change while keyed.

## Range checks
- d48c2be5, the cleared tb head, is an ancestor of 6ca86893. origin/tb/v1.1 is 6ca86893.
- There are two commits and no merges. Author and committer are on8st on both.
- 14 files changed, 764 lines in and 227 out. Most of that is the spec import.
- tb's product/spec equals spec 258129ae (`git diff 258129ae 6ca86893 -- product/spec` is
  empty), so the import is exact.
- Saved for the record: .work/clean-room/r326/diff.txt and msgs.txt.

## Clean-room scan
- Outside product/spec, the hits are:
  - T-A3-79's catalogue title and refs;
  - the test's own drive levels, 255 and 128, and fixture names.
- There are no hits for "stock", "V1.0.1", "V2.0.1" or "factory".
- tb's simulated P-PWR-1 (`capped_drive`, 170 at 100 W) is the bench's simulated value, not a
  radio value.

## Content
- **Both cases key at drive level 255.**
- **The drive-change case.**
  - It reads `LIMIT_FWD_POWER` in force (0118).
  - It takes the drive in force as min(255, tb's simulated P-PWR-1 for the limit), which is A3.4
    rule 4's cap.
  - `lower_drive` picks 128 if that is below the drive in force, else half of it, else None,
    which gives a part.
  - It keys, checks that TX_STATE shows keyed, arms `pa_dac.fail` (when=next, channel 1), then
    sends one High Priority packet with the lower drive.
  - It no longer writes `LIMIT_FWD_POWER`.

  This follows spec 258129ae's row as cleared in review 325.
- **Not applicable versus a part.** In the key case the only False return is "the fixture did
  not fire", which means no drive DAC write at the key. So the change case is recorded as not
  applicable (a note) only when neither case got a drive DAC write. That is 0086's samples-only
  build. If the key case got its failed write and the change case got none, that is a part. That
  matches the row.
- **Tidying.** rf.log is now stopped on every early return, and the fixture is cleared.
- **The unit.** test_a3_79_drive.py has 7 tests on fakes: the levels, the in-force cap,
  not applicable versus part, and the early returns.
- No assert was removed. There is no model run, because these are emulator fixtures; emu reruns
  it.

## Notes
- **N1 (tb, not blocking).** "Not applicable" rests on the key case's fixture not firing. That
  could also happen if the key itself never came: for example the key path refused for another
  reason, though `o.setup` raises Blocked in the TX-locked case. The key case's part would still
  show, so the test cannot pass by this. Still, it would be cleaner to note not applicable only
  when the key case reached keyed (TX_STATE bit 0) with no drive write. That is the positive sign
  of a samples-only build.

## Verdict
CLEARED, no findings. The cleared tb head becomes 6ca86893.
