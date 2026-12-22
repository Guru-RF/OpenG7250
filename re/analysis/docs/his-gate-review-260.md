# HIS gate review 260: tb/v1.1 ad519e87..9f95c590 (0149 (a1) in tb)

Requested by openg7250 on 2026-12-22. Six commits, pushed.

## Range checks
- ad519e87 (the cleared tb head, review 250) is an ancestor of 9f95c590. The range has six
  commits and no merges. origin/tb/v1.1 is 9f95c590. Author and committer are on8st.
- **Spec imports:** each import gives an empty diff against its spec commit, and all three
  spec heads were cleared:
  - f9bcd19c against 077e71be (review 255);
  - 3a50cb83 against 04441c60 (review 258);
  - 3586205e against 109bb3b0, and against 9f95c590 (review 258).
- **tb code:** t_0142.py and t_radio_bodies.py, with their units, and the catalogue. No
  refmodel change.
- Saved for the record: .work/clean-room/r260/tb.diff and msgs.txt.

## The change
- **T-B6-09 (285bfd4c):** 48 and 96 ksps are judged without loss, as before. 192 (and 384 if
  offered) is judged by the marks:
  - every sequence skip has byte 30 bit 0 in a status packet near it (60 ms before to 110 ms
    after);
  - rx_lost rises by at least the packets skipped, and rx_late rises;
  - neither counter rises without a skip;
  - the loss stays within b6_09_loss_share (18 %);
  - a GET_STATS that is not read fails the row.
- **T-B10-55 to -57 (1217155f):** 192 ksps is judged by the same marks.
  - T-B10-55 judges before the key and after the resume. The pause's skip is never matched:
    rx_lost rises by no more than the marked skips' packets plus one each, bit 0 is clear
    during the pause, and the resume skip is still required.
  - 48 and 96 keep "no skip, rx_lost flat".
  - The share is 18 % on emulator builds and the model, and none on a radio target unless
    given, as spec 3586205e says until HIS 90 F4-Q1.
- **9f95c590:** a note that on emulator targets the 18 % and 96-without-loss hold from
  eec20e76 on, with the run's image named (emulator.image, which emu adds).

## The four checks
- **Traceability:** no new hardware statement. HIS 90 is cited only for the radio bound that
  waits on F4-Q1. 0xFFFFFFFF is the 32-bit sequence-number mask, and MHz is the core clock.
- **Tags:** none claimed.
- **Indirect leaks:** none.
- **Safety under 0023 and 0025:** test judging only.
  - Every new branch can fail: an unmarked skip, a counter without a skip, a share over 18 %,
    or no GET_STATS.
  - No radio target gets a share unless one is given.
  - Clean exports 1720 to 1735 OK. The model passes on its no-loss branch, and the loss branch
    is unit-tested.

## Scans
- **Token scan of the added non-spec lines:** 0xFFFFFFFF, MHz and HIS 90, as above.
- **Commit-message scan:** MHz.

## Verdict
CLEARED, no findings. The cleared tb head is now 9f95c590.
