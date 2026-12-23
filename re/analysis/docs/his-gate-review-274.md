# HIS gate review 274: tb/v1.1 e8326ab9..0e39deae (each run has its words)

Requested by openg7250 on 2026-12-23. One commit, 0e39deae, pushed. It answers review 273's
N2.

## Range checks
- e8326ab9 (the cleared tb head, review 273) is an ancestor of 0e39deae. The range has one
  commit and no merges. origin/tb/v1.1 is 0e39deae. Author and committer are on8st.
- Nothing under product/spec changed. Two files changed, 69 lines in: testbench/t_flash.py
  and unit/test_b5_22_bus.py (4 units).
- Saved for the record: .work/clean-room/r274/tb.diff and msgs.txt.

## The change
- **runs_without_words:** with per-word entries on (gate open, any program_word present), each
  "program" entry must have len/32 program_word entries inside it (at least one).
  - The match is by address where both run and words give one: a word address in
    [address, address + len).
  - Otherwise it is by time, from the run's t_us to its t_end_us.
- **A run without all its words** is a part that names the count and the first one. The words
  that are present are still judged.
- **With no per-word entries at all,** it works as before.

## The four checks
- **Traceability:** no hardware statement. FLASH_WORD 32 is the H72x's 256-bit flash word
  (review 262).
- **Tags:** none claimed.
- **Indirect leaks:** none.
- **Safety under 0023 and 0025:** a missing word gives a part, never a pass, so a run can no
  longer go unjudged. Clean export 1753 OK; the model is unchanged.

## Scans
- **Token scan of the added lines:** no hits.
- **Commit-message scan:** no hits.

## Note (not a finding)
- **N1:** the address match does not also bound the words by the run's time. A flash word that
  is programmed again after an erase, for example a store page reused after compaction, has
  the same address in a later run. So a run's count could take in words from another run at
  the same addresses, and a run whose own words are missing could still look complete.
  - Matching on address and time together (a word inside the run's address range and its
    t_us to t_end_us) would rule that out.
  - It does not bind in one SET_CONFIG or update as written, so it is not a finding.

## Verdict
CLEARED, no findings. Review 273's N2 is closed. The cleared tb head is now 0e39deae.
