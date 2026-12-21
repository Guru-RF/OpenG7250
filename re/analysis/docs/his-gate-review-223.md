# HIS gate review 223: fw/v2-m4 f0d1c1f5..320e73f8

Requested by openg7250 on 2026-12-21. Three commits, f81f42fd, 09ff991b and 320e73f8, pushed.

## Range checks
- f0d1c1f5 is an ancestor of 320e73f8. The range has three commits and no merges.
  origin/fw/v2-m4 is 320e73f8. Author and committer are on8st.
- Four files changed, 106 lines in and 11 out: crates/radio/src/mgmt/write.rs,
  crates/radio/src/telemetry.rs, crates/safety/src/cw.rs and crates/safety/src/keypath.rs.
- **Logs, one per commit** (rgate-test-<id>.log): f81f42fd, 09ff991b and 320e73f8 each show
  294 "test result: ok", FAILED 0, FULL-LINE-OK 2, ten RUN and ten CLIPPY-OK,
  "rgate: ended DONE code 0" and their own ==COMMIT==.
- **Flash in those logs:**

  | Commit | Slot A | Slot B |
  |---|---|---|
  | f81f42fd | 229412 | 229412 |
  | 09ff991b | 225748 | 225748 |
  | 320e73f8 | 225780 (86.1 %) | 225764 |

  The commit texts quote the WIP ids' figures, up to 48 B off, as openg7250 says.
- Saved for the record: .work/clean-room/r223/fw.diff and msgs.txt.

## The change
- **f81f42fd:** Log::push gets #[inline(never)]. The same entries, text and order.
- **09ff991b:** PowerLaw::mw gets #[inline(never)], with the body unchanged.
  - A host test compares it with the restated inline formula over every 12-bit word, plus
    4096, 32768 and 65535, for seven sets of constants including the extremes and both None
    cases.
  - It sits on the safety tick's path (limits_input_cal, forward and reverse power). The
    commit gives about 30 added cycles per call from the disassembly, two calls per sample,
    against the 200 us the time model allows the conversions.
- **320e73f8 (keypath.rs, cw.rs):** the CWX hang delay now ends at the last mark's end plus
  hang_ms, compared in us. The space after the mark is inside the delay (spec 44b4ae5d,
  A3.4d, cleared in review 222).
  - The transmission is kept while element_due holds (a mark on, or in mode B a space holding
    a memory) or while a paddle is held.
  - I checked cw.rs: mem decides the next element only with mode_b (line 312). In mode A a
    held paddle keeps the transmission through req.dot and req.dash, so no element is
    dropped.
  - The unkey is the same Released unkey through the same path, so RF goes off first and
    T/R, bias and chain A follow after t_rf_off (HIS 85 terms, the spec's sequence).
  - Host tests cover hang 0, 30, 200 and 2000 ms (unkeyed at mark end + hang, at that ms)
    and a paddle pressed in the space.

## The four checks
- **Traceability:** no new hardware statement. HIS 85 is cited only for names already
  cleared (T/R, bias, chain A).
- **Tags:** none claimed.
- **Indirect leaks:** none. No stock item, value or sequence enters. The hang rule is the
  spec's.
- **Safety under 0023 and 0025:**
  - The hang change can only end a transmission earlier, by up to one space, and only
    through the existing Released unkey. The 1 s cap, the max-TX-time limit and the fault
    paths come before it in the same chain and are unchanged.
  - Moving mw out of line changes the safety tick's code but not its result, and the host
    test pins that. Its timing is an estimate from the disassembly until it is measured (O1).

## Scans
- **Token scan of the diff:** no hits.
- **Commit-message scan:**
  - HIS 85, bias and register: cleared names.
  - 64 MHz: the commit's cycle-to-time conversion. It is the MCU's internal oscillator
    figure, not a crystal, so D1 is not touched.

## Open
- **O1:** emu's step_ticklim_us and step_tickkey_us on the next image set, against the same
  figures on f0d1c1f5. The commit expects no rise above about 1 us. A larger rise is a
  finding on the image set.

## Verdict
CLEARED, no findings. The cleared fw/v2-m4 head is now 320e73f8. O1 is carried to the next
image set.
