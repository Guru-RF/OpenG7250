# HIS gate review 194: fw/v2-m4 06ecebdb..1594966a (risen step maxima before a deliberate restart)

Requested by openg7250, 2026-12-20. Range on origin, fetched. Cleared HIS base: his/next 4333c01a.
openg7250 asked whether the added time before each reset breaks a bound.

## Range

- 06ecebdb is an ancestor of 1594966a; one commit, no merges. Author and committer on8st.
  Files: board/app net.rs, radio mgmt.rs, two test files. No product/spec change.

## Scans

- Token scan of the diff: no hits. Commit-message scan: no hits. No HIS or stock content: a
  console diagnostic line built from the firmware's own step timings.

## Content

- `mgmt::RisenSteps`: the step maxima that rose by at least 10 ms since the last printed load
  line. At most 6 names, then "+N more", at most 240 bytes. Tested at the edges, including
  u64::MAX values.
- `steps_before_reset` runs right before the three `safe_reset` calls in the net task and before
  the net task's trial limit when it is due. The commanded reset records its management step
  first. `printed_steps` is taken where the load line prints. forbidden.rs pins each call site.
- `println!` only fills the console ring (2048 bytes). It never waits, and when the ring is full
  it drops bytes. The time is spent in `commanded_reset`'s blocking `console::flush`. The
  line plus the "net: " prefix and CRLF is at most about 247 bytes, about 21.4 ms at 115200 baud
  8N1.

## The bounds openg7250 asked about

- Safety (A3, 0023, 0025): the delay comes before a reset that is already decided. On each path
  the radio is already safe:
  - the commanded reset and the abandonment pass `rf_gone_for_reset` first;
  - the trial limit runs in a build that keys nothing, and `trial_limit` then reasserts the safe
    state;
  - `safe_reset` calls `safe::reassert` before the flush.

  The flush's wait calls `safe::boot_poll`, and its drain refreshes the IWDG. No RF or PA bound
  is touched. RF gone is already true.
- The commanded reset after its reply (RESTART, FACTORY_RESET and so on): no ms bound in the
  spec between the reply and the reset. 20 ms after the reply plus up to 21 ms is fine.
- T-A1-94, the trial's commanded reset within 100 ms after the reply, and the abandonment
  restart within 100 ms after the 55 reply: both paths now carry the line, and in that test it
  will print (the stretched step rises far more than 10 ms). The worst addition is 21.4 ms. One
  step, as in emu's case, is about 5 ms. The bound holds if the time from the reply to the reset
  on the 3683aa56 count was at most about 78 ms. I have no measured figure for that, so this is
  O1 below. It is a spec timing bound, not a safety bound.
- Note on what was there before: the flush empties the whole ring. Whatever was already queued
  (up to 2048 bytes, about 178 ms) also comes before the reset. That was true before this commit.
  The new line adds at most 247 bytes to it.

## Test log

fw-m4's rgate-test-1594966a.log: "test result: ok" x285, FAILED x0, FULL-LINE-OK, "rgate: ended
DONE code 0", ==COMMIT== 1594966a.

## Verdict

CLEARED, no findings. Cleared fw head 1594966a. No safety bound is broken.

- O1: the next count's T-A1-94 should report both reply-to-reset times, with this line in them,
  against 100 ms. If either one fails, shorten the line (fewer names) or print it before the
  reply. It cannot go after the flush, because nothing may log after the commanded-reset word.
- O2 (on what was there before; not opened by this commit): a nearly full console ring at a
  commanded reset could take T-A1-94 past 100 ms on its own. Worth a look if O1 comes out close.
