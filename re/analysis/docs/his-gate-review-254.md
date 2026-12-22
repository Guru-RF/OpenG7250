# HIS gate review 254: fw/v2-m4 8b798c0d..faaee627 (rx_lost pin)

Requested by openg7250 on 2026-12-22. One commit, faaee627, pushed, test only. It pins the
board half of rx_lost that reviews 253 and its extension found unpinned.

## Range checks
- 8b798c0d (the cleared fw/v2-m4 head, review 248) is an ancestor of faaee627. The range has
  one commit and no merges. origin/fw/v2-m4 is faaee627. Author and committer are on8st.
- One file changed, 19 lines in: crates/layout/tests/forbidden.rs. No product code changed.
- rgate-test-faaee627.log: 294 "test result: ok", FAILED 0, FULL-LINE-OK 2, ten RUN and ten
  CLIPPY-OK, "rgate: ended DONE code 0", ==COMMIT== faaee627. Slot A 228972, unchanged.
- Saved for the record: .work/clean-room/r254/fw.diff and msgs.txt.

## The change
The pin every_block_the_drdy_service_does_not_keep_is_pushed_as_lost_for_rx_lost_0130, in
serve_drdy, checks:
- `let late = WATCH.on_drdy(` is present;
- the one `match late {`, then in order:
  - the taken block's arm;
  - `Service::Take => RING.push_lost(n as u32),` (rx.rs 181);
  - `Service::Lost(blocks) => { if read { bus.read(b); } RING.push_lost(blocks.saturating_mul(n as u32)); }`
    (rx.rs 183 to 187);
- exactly two RING.push_lost calls.

openg7250 reports it was mutation-checked: the test fails with either push removed and passes
when it is restored. The packer's half (ddc.rs samples_lost) was already host-tested, so both
halves of rx_lost are now held.

## The four checks
- **Traceability:** no hardware statement.
- **Tags:** none claimed.
- **Indirect leaks:** none.
- **Safety under 0023 and 0025:** test only. It holds the loss count that 0149 (a1), now
  chosen by ON8ST, relies on for T-B6-09 at 192 ksps.

## Scans
- **Token scan of the added lines:** no hits.
- **Commit-message scan:** no hits.

## Verdict
CLEARED, no findings. The pin 0149's text asked for is in. The cleared fw/v2-m4 head is now
faaee627.
