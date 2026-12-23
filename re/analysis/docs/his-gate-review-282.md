# HIS gate review 282: tb/v1.1 f148db07..d4883c61

Requested by openg7250 on 2026-12-23. One commit, pushed, product side (the test bench). It
answers review 281's F1 and N1.

## Range checks
- f148db07 (the cleared tb head, review 277) is an ancestor of d4883c61. The range has one
  commit and no merges. origin/tb/v1.1 is d4883c61. Author and committer are on8st.
- 4 files changed, 84 lines in and 13 out: t_flash.py, t_stale.py and two unit files. No spec
  change.
- Saved for the record: .work/clean-room/r282/diff.txt and msgs.txt.

## The change
- **F1:** cuts_of() in t_flash.py returns the entries with result "cut" that are not
  per-word entries (is_word: op or kind "program_word"). Every reader that wants a single cut
  goes through it:
  - cut_entry, so cut_at_word and cut_placed;
  - the C-3 setup-cut check;
  - t_a1_86's missing text;
  - t_stale's five "cut entries" texts.
  The run's program entry is the one judged.
- **The "any cut seen" readers (about lines 1027, 1058 and 1333) are unchanged.** That is
  right, because a cut word always comes with its run's cut entry. The "words before the cut"
  sums and word_addresses take op "program" exactly, so they never saw program_word.
- **N1:** start_unseen() is true when start_seen is false, either on the entry or inside
  fpga_bus_during. With the gate open, bus_hold_check leaves such words out of both bus
  checks and gives a part naming how many there are and the first t_us. With start_seen true
  or absent, the word is judged as before. With the gate closed, words are not judged at all.

## Checks
- **Correctness against emu b0d1b9ee:** 281 F1 is closed. The model's order is a
  program_word entry with result cut, then the run with result cut. cuts_of gives the run
  alone, so cut_entry, the setup-cut check (one program cut, then one erase cut) and
  cut_placed see what they saw before 65190cd1.
- **Units:** I ran test_c3 and test_b5_22_bus from a clean export of d4883c61: 55 tests, OK.
  They include:
  - the C3 fake's per-word mode, whose full cut series gives the same result as without it;
  - CutPlaced, which drops a cut word by op and by kind;
  - StartUnseen, where start_seen false is a part (both places it can sit) and true is judged.
- **N1, remaining (for emu's e33e9f74):** where tb looks for start_seen (on the entry or in
  fpga_bus_during) has to match where e33e9f74 writes it. I will check that in its review.
  Until both are cleared, T-B5-22's per-word result does not count.

## The four checks
- **Traceability:** bench terms only: flash.log fields (op, kind, result, start_seen,
  fpga_bus_during) as emu documents them. The unit fakes use the product's store address
  (0104), already in tb.
- **Tags:** none claimed.
- **Indirect leaks:** none. No stock, V1.0.1, V2.0.1 or factory text is in the diff or the
  message. Nothing about the emulator's internals is named, only its entry fields.
- **Safety under 0023 and 0025:** the change is to the bench only. A word whose start was not
  seen becomes a part, never a pass.

## Scans
- **Token scan of the added lines:** only the unit fakes' STORE-relative addresses (no
  literal token hits beyond the scan's "program_word" lines in test_c3).
- **Commit-message scan:** no hits.

## Verdict
CLEARED, no findings. 281 F1 is closed. 281 N1 is closed on the tb side, and waits for emu's
e33e9f74. The cleared tb head is now d4883c61.
