# HIS gate review 84: fw/v2-m1 d635ac4a..f5c1b683 and the image f5c1b683-emu-keys

Date: 2026-12-13. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The range starts at the last cleared m1 head (d635ac4a, review 83), so there is no gap. It is one
commit, f5c1b683, with no merge. On origin, fw/v2-m1 = f5c1b683.

f5c1b683 changes 4 files (+105 -22):

- telemetry.rs: StatusClock keeps its schedule in microseconds (due_us, next_due_us). A packet sent
  late moves none after it. A periodic packet comes at least half a ms after the last one, and an
  input change a whole ms after.
- p2.rs: status_due_us gives the net task its wake time while keyed with an owner.
- net.rs: the net task sleeps until the earlier of the tick and status_due_us.
- forbidden.rs: its source assert follows the call to due_us.

## Checks

- Token scan (r67/scan.py): no hits.
- The change is product timing for B9.4 (the 1 ms keyed status packet, T-B9-01) and the
  emulator's measured gaps on 736638d5. It contains no pin, chip register, CH394 detail or stock
  value. net.rs touches only the select over the existing INT wait, the timer and the fault wake.
  None of these lines are new.
- The image f5c1b683-emu-keys was built by rgate from the reviewed tree (the log is kept as
  r84/img-tail.txt):
  - build.sh is unchanged since d635ac4a;
  - BUILD.txt has "emu_keys_build: true", "build_prf3: mode1" and "revision: f5c1b68320";
  - the image check found no test text in the loaded bytes of the out/ images;
  - out/ holds exactly what SHA256SUMS lists.
  The gate holds an image to its source. It adds no HIS content beyond what the cleared m1 and m3
  sources hold, and the emu-keys build's simulated values are already cleared. openg7250 checked
  EMU-SHA256SUMS.

## Verdict

CLEARED, no findings. The cleared m1 head is now f5c1b683, and the image f5c1b683-emu-keys is cleared
with it.
