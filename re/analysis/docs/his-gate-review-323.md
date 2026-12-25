# HIS gate review 323: tb/v1.1 57629d6d..d48c2be5 (319 N1)

Requested by openg7250 on 2026-12-25. One pushed commit on the product side (the bench). It
answers 319 N1: T-B8-16 now judges its in-fault case, the shadowed bodies are removed, and a
unit guards against duplicate test ids.

## Range checks
- 57629d6d, the cleared tb head, is an ancestor of d48c2be5. origin/tb/v1.1 is d48c2be5.
- There is one commit and no merges. Author and committer are on8st.
- 4 files changed, 77 lines in and 73 out:
  - t_b10_more.py, t_proposed.py and t_radio_bodies.py;
  - a new unit, test_registry_unique.py.
- Saved for the record: .work/clean-room/r323/diff.txt and msgs.txt.

## Clean-room scan
- The scan hits only the band edges (14.35 and 18.068 MHz, Table A3-0) and the test's 15 MHz.
- There are no hits for "stock", "V1.0.1", "V2.0.1" or "factory".

## Content
- **T-B8-16 (t_proposed).** The part "armed and in fault ... not built here" is gone. A case
  now builds it:
  - it arms;
  - it raises the PA temperature above T4 and waits through PaFilter on the filtered value
    (P-SEN-4);
  - the fault entry drops the arm (A3.5);
  - it checks that ATU_TUNE = 1 is rejected with NOT_ARMED and that no cycle starts later.

  The in-fault case runs last, because the fault stays until leave's power cycle. The body is
  `own_boot=True, whole=True`, and leave(ctx) is in its `finally`, so the fault cannot leak into
  the next test. Its other cases are unchanged:
  - inhibited at T3;
  - DUC0 outside the ranges;
  - 0084's band at 0 W.

  It is the old t_radio_bodies case, now in the body that runs.
- **T-B10-12 (t_proposed).** The old body in t_b10_more is removed. Its one case the new body
  lacked, "DUC0 retuned after the arm to 15 MHz", is added through `no_key(..., retune=)`. The
  check is the same: no key, and TX_STATE bit 3.
- **T-B8-16's shadowed body** in t_radio_bodies is removed.
- **test_registry_unique.** It parses every module's `@test(...)` decorators with ast. It fails
  on a duplicate id, or on an id it cannot read as a literal (`@test(*IDS)`). It has a finder
  test, and a lower bound of 300 registrations. openg7250 reports that it fails before this
  commit on T-B8-16 and T-B10-12, and passes after.
- **The model rerun my3cok5y.** As openg7250 reports it:
  - unlocked: T-B8-16 and T-B10-12 pass;
  - locked: both blocked, with TX locked, as before;
  - settle: both pass;
  - T-B8-16 is whole, so the in-fault case is judged.

  I did not rerun it, or the units (1825 OK).
- No assert was removed without a replacement: the old bodies' checks are carried into the
  bodies that run.

## Verdict
CLEARED, no findings. 319 N1 is closed on the tb side. The cleared tb head becomes d48c2be5.
Checklist section 4's two open ids can now be closed by spec on my3cok5y's results.
