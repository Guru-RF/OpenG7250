# HIS gate review 244: fw/v2-m4 78191b7b..d0421b5a

Requested by openg7250 on 2026-12-22. One commit, d0421b5a, pushed. It answers review 242's
N1, together with a flash saving.

## Range checks
- 78191b7b (the cleared fw/v2-m4 head, review 242) is an ancestor of d0421b5a. The range has
  one commit and no merges. origin/fw/v2-m4 is d0421b5a. Author and committer are on8st.
- Three files changed, 37 lines in and 6 out: board/app/src/cw_timer.rs,
  crates/proto/src/netcfg.rs and crates/safety/src/cw_timer.rs.
- rgate-test-d0421b5a.log: 294 "test result: ok", FAILED 0, FULL-LINE-OK 2, ten RUN and ten
  CLIPPY-OK, "rgate: ended DONE code 0", ==COMMIT== d0421b5a. Slot A 228972 (87.3 %, -320 B).
- Saved for the record: .work/clean-room/r244/fw.diff and msgs.txt.

## The change
- **242 N1:** CwShared::sync, on a change from active to inactive, clears the shared output
  and returns `off`. The board's cw_timer::sync writes the output off inside the same
  interrupt::free section. force_off stays at the unkey.
  - Host test: the output goes off once, and a second sync to inactive gives no write.
- **Flash:** g7250_proto::netcfg::valid_mask gets #[inline(never)] (seven inlined copies).
  It is used by netcfg's subnet and address checks and mgmt.rs's broadcast and own-address
  check, which are off the DRDY path and the safety tick.

## The four checks
- **Traceability:** no hardware statement.
- **Tags:** none claimed.
- **Indirect leaks:** none.
- **Safety under 0023 and 0025:** the element output now goes off at whichever comes first,
  the sync or force_off, always under the lock. The valid_mask change only moves code: the
  same function, out of line.

## Scans
- **Token scan of the added lines:** no hits.
- **Commit-message scan:** none beyond the earlier names.

## Verdict
CLEARED, no findings. Review 242's N1 is closed. The cleared fw/v2-m4 head is now d0421b5a.
