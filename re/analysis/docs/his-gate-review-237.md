# HIS gate review 237: tb/v1.1 7607667e..383e0a14

Requested by openg7250 on 2026-12-22. One commit, 383e0a14, pushed.

## Range checks
- 7607667e (the cleared tb head, review 235) is an ancestor of 383e0a14. The range has one
  commit and no merges. origin/tb/v1.1 is 383e0a14. Author and committer are on8st.
- Six files changed, 212 lines in and 24 out:
  - product/refmodel: src/radio.rs and tests/rfpath.rs;
  - testbench: t_cw.py and t_emu_b10.py, with their units.
- Nothing under product/spec changed in the range. tb's spec copy still equals 6775dca2 (as
  imported in review 235). The 8eb6a537 change is editorial and not yet imported.
- Saved for the record: .work/clean-room/r237/tb.diff and msgs.txt.

## The change
- **(a) T-B10-51 case (2):** the press packet moves DUC0 to 7.1 MHz, another RF-path state
  (as T-A3-56's F7 and F14), and the dot is released 5 ms later.
  - Judged over 300 ms: no mark, no rf 1, nothing latched, and TX_STATE bit 0 = 0 right after
    the train.
  - DUC0 goes back to F_TX afterwards.
- **(b) Bench bug fixed:** Host.write's keepalive went out as a default High Priority packet
  (DUC0 14.2 MHz, drive 0) in the CW rows. Cw now builds every packet through Cw.hp(), which
  keeps hp_kw at the session's state.
- **(c) The first-element cases:** DDC0 is put in DUC0's band and the relays settle first, so
  case (1) has no RF-path change pending.
- **(d) Reference model:** a CWX key at the end of item 3's wait needs the paddle request
  still asserted. If it was released during the wait, the key is refused, with no element and
  no latch. Once item 4 has started, the element is sent whole, as B10.5a item 4 (6775dca2)
  says. There is a new model test for the item 3 release.

## The four checks
- **Traceability:** no hardware statement. The 7.1 and 14.05 MHz and the LPF band are the
  spec's band table and T-A3-56's frequencies. "latch" is the key path's first-press latch.
  0x201 is a TX_STATE value in a unit test.
- **Tags:** none claimed.
- **Indirect leaks:** none.
- **Safety under 0023 and 0025:**
  - The model refuses a key whose paddle was released in item 3's wait. That is stricter, and
    matches fw's dd920ac1 (review 234).
  - The bench fix stops the CW rows' register reads from sending a default packet that
    changed DUC0 and the drive mid-run.
  - Clean export 1680 OK; cargo 218, debug and release.

## Scans
- **Token scan of the added lines:** MHz, latch, 0x201 and 0x00000201, as explained above.
- **Commit-message scan:** MHz and latch.

## Verdict
CLEARED, no findings. The cleared tb head is now 383e0a14.
