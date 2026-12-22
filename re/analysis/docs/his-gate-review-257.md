# HIS gate review 257: fw/v2-m4 faaee627..eec20e76 (0149 (a1) cost work)

Requested by openg7250 on 2026-12-22. One commit, eec20e76, pushed: levers (iii) and (iv) of
0149 (a1), not (i).

## Range checks
- faaee627 (the cleared fw/v2-m4 head, review 254) is an ancestor of eec20e76. The range has
  one commit and no merges. origin/fw/v2-m4 is eec20e76. Author and committer are on8st.
- Five files changed, 60 lines in and 8 out: board/app/src fpga.rs and rx.rs; crates/radio
  ddc.rs; crates/safety fpga_gate.rs; forbidden.rs.
- rgate-test-eec20e76.log: 294 "test result: ok", FAILED 0, FULL-LINE-OK 2, ten RUN and ten
  CLIPPY-OK, "rgate: ended DONE code 0", ==COMMIT== eec20e76. Release slot A 228972,
  unchanged.
- Saved for the record: .work/clean-room/r257/fw.diff and msgs.txt.

## The change
- **(iv), the forbidden-command check:**
  - FORBIDDEN_MASK is built at compile time from FORBIDDEN_COMMANDS, with a compile-time
    assertion that each code is below 32.
  - forbidden_command(code) is `code < 32 && (MASK >> code) & 1 != 0`.
  - A host test checks that it equals FORBIDDEN_COMMANDS.contains for all 256 codes.
  - Bus::command still checks before the latch. The pin follows the new call with the same
    assertion, "the check before the latch".
- **(iii), the DRDY service:**
  - serve_drdy reads the ring's second piece only when it is not empty, that is, when the
    block wraps.
  - Ring::push_with's `% SPAN` and `% N` become `below()`, one conditional subtraction each.
    Every argument is less than twice the modulus: head and tail are below SPAN = 2N, and len
    is at most N. A host test checks below() against % over 0 to 2·SPAN.

## The four checks
- **Traceability:** no hardware statement. The forbidden command list itself is unchanged;
  only how it is tested changes.
- **Tags:** none claimed.
- **Indirect leaks:** none.
- **Safety under 0023 and 0025:**
  - The forbidden-command guard is equivalent for every possible code, so no command can slip
    through, and it still sits before the latch.
  - The ring's arithmetic is equivalent over its whole range.
  - No change in a release, which has no bus path (slot A unchanged).

## Scans
- **Token scan of the added lines:** no hits.
- **Commit-message scan:** none of concern.

## Note
The measured gain (192 ksps 595 to 546 us a ms, 96 ksps 466 to 417, 48 ksps 401 to 352, on the
listings) is fw-m4's figure and is consistent with A3.10's text as applied in 0149 (a1). It does
not change what the spec states: 192 still exceeds the 500 us budget and stays with counted
losses.

## Verdict
CLEARED, no findings. The cleared fw/v2-m4 head is now eec20e76.
